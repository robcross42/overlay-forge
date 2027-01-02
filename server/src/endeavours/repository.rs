use super::{
    invalid,
    model::{title, Command, Draft, Status, Version},
    Result,
};
use crate::{error::ApiError, repository::BrowserSession, security::seconds};
use axum::http::StatusCode;
use rusqlite::{params, Connection, Params, Row};
use serde_json::{json, Value};
use uuid::Uuid;

fn unavailable(_: rusqlite::Error) -> ApiError {
    ApiError::unavailable()
}

pub fn granted(db: &Connection, owner: &str, email: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM endeavour_access WHERE owner=?1 AND member=?2)",
        [owner, email],
        |row| row.get(0),
    )
}

struct Board<'a> {
    db: &'a Connection,
    owner: &'a str,
    admin: bool,
}

pub fn execute(
    connection: &mut Connection,
    owner: &str,
    hash: &str,
    session: &BrowserSession,
    input: Command,
) -> Result<Value> {
    let tx = connection.transaction().map_err(unavailable)?;
    // A session may have switched to preview or been revoked while the body was in flight.
    let current: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM browser_session s
        WHERE s.token_hash=?1 AND s.email=?2 AND s.expires_at>?3
        AND EXISTS(SELECT 1 FROM browser_family_preview p WHERE p.token_hash=s.token_hash)=?4)",
            params![hash, session.email, seconds(), session.family_preview],
            |row| row.get(0),
        )
        .map_err(unavailable)?;
    if !current
        || (owner != session.email && !granted(&tx, owner, &session.email).map_err(unavailable)?)
    {
        return Err(ApiError::forbidden());
    }
    let board = Board {
        db: &tx,
        owner,
        admin: session.email == owner && !session.family_preview,
    };
    if session.family_preview && !matches!(input, Command::Read) {
        return Err(ApiError::forbidden());
    }
    let pending = matches!(input, Command::Pending);
    match input {
        Command::Read => (),
        Command::Pending if board.admin => (),
        Command::Grant { email, enabled } if board.admin => board.grant(&email, enabled)?,
        Command::Workspace {
            id,
            title: name,
            shared,
            archived,
        } if board.admin => {
            let name = title(&name)?;
            if let Some(id) = id {
                changed(tx.execute("UPDATE endeavour SET title=?1, shared=?2, archived=?3 WHERE id=?4 AND owner=?5",
                    params![name,shared,archived,id,owner]))?;
            } else {
                tx.execute(
                    "INSERT INTO endeavour(id,owner,title,shared) VALUES(?1,?2,?3,?4)",
                    params![Uuid::new_v4().to_string(), owner, name, shared],
                )
                .map_err(unavailable)?;
            }
        }
        Command::Save {
            workspace,
            existing,
            draft,
        } => board.save(&workspace, existing, draft)?,
        Command::Snooze { item } if board.admin => {
            changed(tx.execute("UPDATE endeavour_item SET snoozed=?1, revision=revision+1
                WHERE id=?2 AND revision=?3 AND status NOT IN ('done','canceled') AND kind!='contact'
                AND workspace IN (SELECT id FROM endeavour WHERE owner=?4 AND archived=0)",
                params![seconds()+3600,item.id,item.revision,owner]))?;
        }
        Command::Post { workspace, body } => {
            board.require_workspace(&workspace, true)?;
            let body = body.trim();
            if body.is_empty() || body.chars().count() > 2000 {
                return Err(invalid("Enter a message of 1–2000 characters."));
            }
            let author = session
                .name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Family member");
            tx.execute(
                "INSERT INTO endeavour_message(workspace,author,body,sent) VALUES(?1,?2,?3,?4)",
                params![workspace, author, body, seconds()],
            )
            .map_err(unavailable)?;
        }
        _ => return Err(ApiError::forbidden()),
    }
    let snapshot = board.snapshot(pending)?;
    tx.commit().map_err(unavailable)?;
    Ok(snapshot)
}

fn changed(count: rusqlite::Result<usize>) -> Result<()> {
    if count.map_err(unavailable)? != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Item changed. Refresh and try again.",
        ));
    }
    Ok(())
}

impl Board<'_> {
    fn grant(&self, email: &str, enabled: bool) -> Result<()> {
        if enabled {
            self.db
                .execute(
                    "INSERT OR IGNORE INTO endeavour_access(owner,member)
                SELECT ?1,email FROM browser_access WHERE email=?2 AND email!=?1 AND approved=1",
                    [self.owner, email],
                )
                .map_err(unavailable)?;
            if !granted(self.db, self.owner, email).map_err(unavailable)? {
                return Err(invalid("Choose an approved family account."));
            }
        } else {
            self.db
                .execute(
                    "DELETE FROM endeavour_access WHERE owner=?1 AND member=?2",
                    [self.owner, email],
                )
                .map_err(unavailable)?;
        }
        Ok(())
    }

    fn require_workspace(&self, id: &str, shared_only: bool) -> Result<()> {
        let allowed: bool = self
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM endeavour
            WHERE owner=?1 AND id=?2 AND archived=0 AND (shared=1 OR ?3))",
                params![self.owner, id, !shared_only],
                |row| row.get(0),
            )
            .map_err(unavailable)?;
        if !allowed {
            return Err(ApiError::forbidden());
        }
        Ok(())
    }

    fn save(&self, workspace: &str, existing: Option<Version>, mut draft: Draft) -> Result<()> {
        if !self.admin && (existing.is_some() || !draft.family_contribution()) {
            return Err(ApiError::forbidden());
        }
        self.require_workspace(workspace, !self.admin)?;
        draft.validate()?;
        let kind = json!(draft.kind);
        let status = json!(draft.status);
        let completed = (draft.status == Status::Done).then(seconds);
        let (id, revision) = existing
            .map(|item| (item.id, Some(item.revision)))
            .unwrap_or_else(|| (Uuid::new_v4().to_string(), None));
        // Share the parameter mapping for inserts and version-checked edits.
        let sql = if revision.is_some() {
            "UPDATE endeavour_item SET title=?4, planned=?5, due=?6, step=?7, link=?8,
             shared=?9, notes=?10, status=?11, completed=CASE WHEN status=?11 THEN completed ELSE ?12 END,
             snoozed=CASE WHEN status=?11 AND planned=?5 AND due=?6 THEN snoozed END, revision=revision+1
             WHERE id=?1 AND workspace=?2 AND kind=?3 AND revision=?13"
        } else {
            "INSERT INTO endeavour_item(id,workspace,kind,title,planned,due,step,link,shared,notes,status,completed,revision)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,COALESCE(?13,1))"
        };
        changed(self.db.execute(
            sql,
            params![
                id,
                workspace,
                kind.as_str(),
                draft.title,
                draft.planned,
                draft.due,
                draft.step,
                draft.link,
                draft.shared,
                draft.notes,
                status.as_str(),
                completed,
                revision
            ],
        ))
    }

    fn rows(
        &self,
        sql: &str,
        params: impl Params,
        map: impl Fn(&Row<'_>) -> rusqlite::Result<Value>,
    ) -> Result<Vec<Value>> {
        let mut statement = self.db.prepare(sql).map_err(unavailable)?;
        let rows = statement.query_map(params, map).map_err(unavailable)?;
        rows.collect::<rusqlite::Result<_>>().map_err(unavailable)
    }

    fn snapshot(&self, pending: bool) -> Result<Value> {
        let workspaces = if pending {
            Vec::new()
        } else {
            self.rows("SELECT id,title,shared,archived FROM endeavour
            WHERE owner=?1 AND (?2 OR (shared=1 AND archived=0)) ORDER BY archived,title COLLATE NOCASE",
            params![self.owner,self.admin], |row| Ok(json!({
                "id":row.get::<_,String>(0)?, "title":row.get::<_,String>(1)?,
                "shared":row.get::<_,bool>(2)?, "archived":row.get::<_,bool>(3)?
            })))?
        };
        let items = self.rows("SELECT i.id,i.workspace,i.kind,i.title,i.planned,i.due,i.step,i.link,i.shared,
                i.status,i.completed,i.revision,i.notes,i.snoozed
            FROM endeavour_item i JOIN endeavour e ON i.workspace=e.id
            WHERE e.owner=?1 AND e.archived=0 AND (?2 OR (e.shared=1 AND i.shared=1))
            AND (NOT ?3 OR (i.kind!='contact' AND i.status NOT IN ('done','canceled') AND (i.planned!='' OR i.due!='')))
            ORDER BY i.rowid DESC",params![self.owner,self.admin,pending], |row| self.item(row, pending))?;
        let mut data = json!({"workspaces":workspaces,"items":items,"admin":self.admin});
        if pending {
            return Ok(data);
        }
        data["messages"] = Value::Array(self.rows("SELECT m.id,m.workspace,m.author,m.body,m.sent
            FROM endeavour_message m JOIN endeavour e ON e.id=m.workspace
            WHERE e.owner=?1 AND e.shared=1 AND e.archived=0 ORDER BY m.id", [self.owner], |row| Ok(json!({
                "id":row.get::<_,i64>(0)?, "workspace":row.get::<_,String>(1)?, "author":row.get::<_,String>(2)?,
                "body":row.get::<_,String>(3)?, "sent":row.get::<_,i64>(4)?
            })))?);
        if self.admin {
            data["members"] = Value::Array(self.rows("SELECT email, EXISTS(SELECT 1 FROM endeavour_access
                WHERE owner=?1 AND member=email) FROM browser_access WHERE approved=1 AND email!=?1 ORDER BY email",
                [self.owner], |row| Ok(json!({"email":row.get::<_,String>(0)?,"enabled":row.get::<_,bool>(1)?})))?);
        }
        Ok(data)
    }

    fn item(&self, row: &Row<'_>, pending: bool) -> rusqlite::Result<Value> {
        let mut item = json!({
            "id":row.get::<_,String>(0)?, "workspace":row.get::<_,String>(1)?, "kind":row.get::<_,String>(2)?,
            "title":row.get::<_,String>(3)?, "planned":row.get::<_,String>(4)?, "due":row.get::<_,String>(5)?,
            "step":row.get::<_,String>(6)?, "link":row.get::<_,String>(7)?, "shared":row.get::<_,bool>(8)?,
            "status":row.get::<_,String>(9)?, "completed":row.get::<_,Option<u64>>(10)?
        });
        if self.admin {
            if !pending {
                item["revision"] = json!(row.get::<_, i64>(11)?);
                item["notes"] = json!(row.get::<_, String>(12)?);
            }
            item["snoozed"] = json!(row.get::<_, Option<u64>>(13)?);
        }
        Ok(item)
    }
}
