mod photos;

use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Input(&'static str),
    Missing,
    Conflict,
    Unavailable,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Input(message) => message,
            Self::Missing => "This physical copy was not found.",
            Self::Conflict => "This copy has changed. Reopen it before saving.",
            Self::Unavailable => "Physical Inventory storage is unavailable.",
        })
    }
}
impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self::Unavailable
    }
}
impl From<serde_json::Error> for Error {
    fn from(_: serde_json::Error) -> Self {
        Self::Unavailable
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Identity {
    player: String,
    season: String,
    set_name: String,
    card_number: String,
    parallel: String,
}

impl Identity {
    fn search_text(&self) -> String {
        [
            &self.player,
            &self.season,
            &self.set_name,
            &self.card_number,
            &self.parallel,
        ]
        .map(String::as_str)
        .join(" ")
        .to_lowercase()
    }

    fn normalize(&mut self) -> Result<()> {
        for value in [
            &mut self.player,
            &mut self.season,
            &mut self.set_name,
            &mut self.card_number,
            &mut self.parallel,
        ] {
            normalize(value, 240, false)?;
        }
        if self.player.is_empty() {
            return Err(Error::Input("Enter a player or select a catalogue match."));
        }
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    identity: Identity,
    catalogue_id: Option<i64>,
    serial: Option<u32>,
    print_run: Option<u32>,
    condition_notes: String,
    location: String,
}

impl Draft {
    fn normalize(&mut self) -> Result<()> {
        self.identity.normalize()?;
        normalize(&mut self.location, 240, false)?;
        normalize(&mut self.condition_notes, 4096, true)?;
        if self.serial == Some(0)
            || self.print_run == Some(0)
            || matches!((self.serial, self.print_run), (Some(serial), Some(run)) if serial > run)
        {
            return Err(Error::Input(
                "Enter positive serial numbers. The serial cannot exceed the print run.",
            ));
        }
        Ok(())
    }

    fn search_text(&self, id: &str) -> String {
        format!(
            "{} {} {} {} {}",
            self.identity.search_text(),
            self.location,
            self.condition_notes,
            self.serial.map(|n| n.to_string()).unwrap_or_default(),
            id
        )
        .to_lowercase()
    }
}

fn normalize(value: &mut String, limit: usize, multiline: bool) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.len() > limit
        || trimmed
            .chars()
            .any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t')))
    {
        return Err(Error::Input(
            "One of the text fields is too long or contains unsupported characters.",
        ));
    }
    *value = trimmed.to_owned();
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command {
    List {
        query: String,
        offset: u32,
    },
    Catalogue {
        query: String,
    },
    Open {
        id: Uuid,
    },
    Save {
        id: Uuid,
        revision: u32,
        draft: Draft,
        front: Option<String>,
        back: Option<String>,
    },
}

#[derive(Serialize)]
struct Copy {
    id: String,
    revision: u32,
    draft: Draft,
}

#[derive(Serialize)]
struct Match {
    id: i64,
    identity: Identity,
}

pub struct PhysicalInventory {
    database: Mutex<Connection>,
    catalogue: Option<PathBuf>,
}

impl PhysicalInventory {
    /// The caller supplies a private app-data location outside any static document root.
    pub fn open(directory: &Path, catalogue: Option<PathBuf>) -> Result<Self> {
        private_directory(directory)?;
        let database_path = directory.join("physical-inventory.sqlite3");
        match std::fs::symlink_metadata(&database_path) {
            Ok(metadata) if metadata.is_file() => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(Error::Unavailable),
        }
        let mut database = Connection::open(database_path)?;
        database.busy_timeout(Duration::from_secs(5))?;
        let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match transaction.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))? {
            0 => transaction.execute_batch(
                "CREATE TABLE physical_copies (
                    id TEXT PRIMARY KEY, revision INTEGER NOT NULL,
                    draft TEXT NOT NULL, search_text TEXT NOT NULL,
                    front BLOB NOT NULL, back BLOB NOT NULL
                );
                PRAGMA user_version=1;",
            )?,
            1 => {}
            _ => return Err(Error::Unavailable),
        }
        transaction.commit()?;
        Ok(Self {
            database: Mutex::new(database),
            catalogue,
        })
    }

    pub fn run(&self, command: Command) -> Result<Value> {
        let db = self.database.lock().map_err(|_| Error::Unavailable)?;
        match command {
            Command::List { mut query, offset } => {
                normalize(&mut query, 240, false)?;
                let mut statement = db.prepare(
                    "SELECT id,revision,draft FROM physical_copies
                     WHERE instr(search_text,?1)>0 OR ?1=''
                     ORDER BY rowid DESC LIMIT 51 OFFSET ?2",
                )?;
                let mut copies = statement
                    .query_map(params![query.to_lowercase(), offset], copy_row)?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                let more = copies.len() > 50;
                copies.truncate(50);
                Ok(json!({ "copies": copies, "more": more }))
            }
            Command::Catalogue { query } => self.search_catalogue(query),
            Command::Open { id } => {
                let (copy, front, back) = db
                    .query_row(
                        "SELECT id,revision,draft,front,back FROM physical_copies WHERE id=?1",
                        [id.to_string()],
                        |row| {
                            Ok((
                                copy_row(row)?,
                                row.get::<_, Vec<u8>>(3)?,
                                row.get::<_, Vec<u8>>(4)?,
                            ))
                        },
                    )
                    .optional()?
                    .ok_or(Error::Missing)?;
                Ok(
                    json!({ "copy": copy, "front": STANDARD.encode(front), "back": STANDARD.encode(back) }),
                )
            }
            Command::Save {
                id,
                revision,
                mut draft,
                front,
                back,
            } => {
                let id = id.to_string();
                let existing = db
                    .query_row(
                        "SELECT id,revision,draft FROM physical_copies WHERE id=?1",
                        [&id],
                        copy_row,
                    )
                    .optional()?;
                if existing.as_ref().map_or(0, |copy| copy.revision) != revision {
                    return Err(Error::Conflict);
                }
                if let Some(catalogue_id) = draft.catalogue_id {
                    draft.identity = match existing
                        .filter(|copy| copy.draft.catalogue_id == Some(catalogue_id))
                    {
                        Some(copy) => copy.draft.identity,
                        None => lookup_catalogue(self.catalogue.as_deref(), catalogue_id)?,
                    };
                }
                draft.normalize()?;
                let front = front.map(photos::prepare).transpose()?;
                let back = back.map(photos::prepare).transpose()?;
                let search = draft.search_text(&id);
                let data = serde_json::to_string(&draft)?;
                if revision == 0 {
                    let front = front.ok_or(Error::Input("Add a front photo."))?;
                    let back = back.ok_or(Error::Input("Add a back photo."))?;
                    let changed = db.execute(
                        "INSERT INTO physical_copies VALUES (?1,1,?2,?3,?4,?5) ON CONFLICT(id) DO NOTHING",
                        params![id,data,search,front,back]
                    )?;
                    if changed != 1 {
                        return Err(Error::Conflict);
                    }
                } else {
                    let changed = db.execute(
                        "UPDATE physical_copies SET revision=revision+1, draft=?2, search_text=?3,
                            front=COALESCE(?4,front),back=COALESCE(?5,back) WHERE id=?1 AND revision=?6",
                        params![id,data,search,front,back,revision]
                    )?;
                    if changed != 1 {
                        return Err(Error::Conflict);
                    }
                }
                Ok(json!(Copy {
                    id,
                    revision: revision + 1,
                    draft
                }))
            }
        }
    }

    fn search_catalogue(&self, mut query: String) -> Result<Value> {
        normalize(&mut query, 240, false)?;
        let Some(db) = catalogue_db(self.catalogue.as_deref())? else {
            return Ok(json!({ "available": false, "matches": [] }));
        };
        let mut statement = db.prepare(
            "SELECT id,data FROM catalogue_cards
             WHERE needs_review=0 AND (?1='' OR instr(lower(
                coalesce(json_extract(data,'$.player'),'') || ' ' ||
                coalesce(json_extract(data,'$.season'),'') || ' ' ||
                coalesce(json_extract(data,'$.set_name'),'') || ' ' ||
                coalesce(json_extract(data,'$.card_number'),'') || ' ' ||
                coalesce(json_extract(data,'$.parallel'),'')
             ),?1)>0) ORDER BY id DESC LIMIT 20",
        )?;
        let matches = statement
            .query_map([query.to_lowercase()], match_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({ "available": true, "matches": matches }))
    }
}

fn copy_row(row: &Row<'_>) -> rusqlite::Result<Copy> {
    Ok(Copy {
        id: row.get(0)?,
        revision: row.get(1)?,
        draft: decode(row, 2)?,
    })
}

fn decode<T: serde::de::DeserializeOwned>(row: &Row<'_>, column: usize) -> rusqlite::Result<T> {
    serde_json::from_str(&row.get::<_, String>(column)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

fn match_row(row: &Row<'_>) -> rusqlite::Result<Match> {
    #[derive(Deserialize)]
    struct CatalogueCard {
        player: String,
        season: String,
        set_name: String,
        card_number: String,
        parallel: String,
    }
    let CatalogueCard {
        player,
        season,
        set_name,
        card_number,
        parallel,
    } = decode(row, 1)?;
    Ok(Match {
        id: row.get(0)?,
        identity: Identity {
            player,
            season,
            set_name,
            card_number,
            parallel,
        },
    })
}

fn catalogue_db(path: Option<&Path>) -> Result<Option<Connection>> {
    let Some(path) = path else {
        return Ok(None);
    };
    if !path.is_file() {
        return Ok(None);
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let present: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='catalogue_cards')",
        [],
        |row| row.get(0),
    )?;
    Ok(present.then_some(db))
}

fn lookup_catalogue(path: Option<&Path>, id: i64) -> Result<Identity> {
    let missing = Error::Input(
        "This catalogue match is unavailable. Search again or enter the card manually.",
    );
    let db = catalogue_db(path)?.ok_or(Error::Input(
        "The catalogue is unavailable. Enter the card manually.",
    ))?;
    db.query_row(
        "SELECT id,data FROM catalogue_cards WHERE id=?1 AND needs_review=0",
        [id],
        match_row,
    )
    .optional()?
    .map(|entry| entry.identity)
    .ok_or(missing)
}

fn private_directory(path: &Path) -> Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(Error::Unavailable),
    }
    let metadata = path.symlink_metadata().map_err(|_| Error::Unavailable)?;
    if !metadata.is_dir() {
        return Err(Error::Unavailable);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(Error::Unavailable);
        }
    }
    Ok(())
}
