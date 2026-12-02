use crate::{
    error::ApiError,
    github::{FetchError, RepositoryName, Snapshot},
    security::random_token,
    Shared,
};
use axum::{
    extract::{FromRequest, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use overlay_forge_projects::{
    domain::{Project, ProjectDraft, ProjectQuery},
    repository::ProjectRepository,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

pub struct BrowserProjects {
    database: Mutex<Connection>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GitHubLink {
    repository: String,
    snapshot: Option<Snapshot>,
    error: Option<FetchError>,
}

#[derive(Serialize)]
struct ProjectEntry {
    #[serde(flatten)]
    project: Project,
    github: Option<GitHubLink>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Command {
    List {
        query: ProjectQuery,
    },
    Save {
        id: Option<String>,
        draft: ProjectDraft,
    },
    Archive {
        id: String,
        archived: bool,
    },
    Delete {
        id: String,
        confirmation: String,
    },
    Link {
        id: String,
        repository: String,
    },
    Unlink {
        id: String,
    },
    Refresh {
        id: String,
    },
}

enum ProjectError {
    Api(ApiError),
    Catalog(String),
}

impl From<ApiError> for ProjectError {
    fn from(error: ApiError) -> Self {
        Self::Api(error)
    }
}

impl From<rusqlite::Error> for ProjectError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Api(ApiError::unavailable())
    }
}

impl From<serde_json::Error> for ProjectError {
    fn from(_: serde_json::Error) -> Self {
        Self::Api(ApiError::unavailable())
    }
}

impl IntoResponse for ProjectError {
    fn into_response(self) -> Response {
        match self {
            Self::Api(error) => error.into_response(),
            Self::Catalog(message) => {
                (StatusCode::BAD_REQUEST, Json(json!({"error": message}))).into_response()
            }
        }
    }
}

impl BrowserProjects {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let connection = Connection::open(path)?;
        connection.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
        ProjectRepository::initialize(&connection)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS obj_host_project_github (
            project_id TEXT PRIMARY KEY REFERENCES obj_host_project(id) ON DELETE CASCADE,
            link_id TEXT NOT NULL, repository TEXT NOT NULL, snapshot TEXT, fetch_error TEXT
        );",
        )?;
        Ok(Self {
            database: Mutex::new(connection),
        })
    }

    fn connection(&self) -> Result<MutexGuard<'_, Connection>, ProjectError> {
        self.database
            .lock()
            .map_err(|_| ApiError::unavailable().into())
    }

    fn catalog(&self) -> ProjectRepository<'_> {
        ProjectRepository::new(&self.database)
    }

    fn list(&self, query: &ProjectQuery) -> Result<Vec<ProjectEntry>, ProjectError> {
        let projects = self.catalog().list(query).map_err(ProjectError::Catalog)?;
        let connection = self.connection()?;
        let mut links = connection.prepare_cached(
            "SELECT repository,snapshot,fetch_error FROM obj_host_project_github WHERE project_id=?1",
        )?;
        projects
            .into_iter()
            .map(|project| {
                let row: Option<(String, Option<String>, Option<String>)> = links
                    .query_row([&project.id], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                    })
                    .optional()?;
                let github = row
                    .map(|(repository, snapshot, error)| -> Result<_, ProjectError> {
                        Ok(GitHubLink {
                            repository,
                            snapshot: snapshot.as_deref().map(serde_json::from_str).transpose()?,
                            error: error.as_deref().map(serde_json::from_str).transpose()?,
                        })
                    })
                    .transpose()?;
                Ok(ProjectEntry { project, github })
            })
            .collect()
    }

    fn link(&self, id: &str, repository: RepositoryName) -> Result<(), ProjectError> {
        self.catalog().seed_once().map_err(ProjectError::Catalog)?;
        let count = self.connection()?.execute(
            "INSERT INTO obj_host_project_github(project_id,link_id,repository)
             SELECT id,?2,?3 FROM obj_host_project WHERE id=?1
             ON CONFLICT(project_id) DO NOTHING",
            params![id, random_token(), repository.as_str()],
        )?;
        if count == 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Refresh Projects. This project no longer exists or already has a GitHub link.",
            )
            .into());
        }
        Ok(())
    }

    fn unlink(&self, id: &str) -> Result<(), ProjectError> {
        self.connection()?.execute(
            "DELETE FROM obj_host_project_github WHERE project_id=?1",
            [id],
        )?;
        Ok(())
    }

    fn linked_repository(&self, id: &str) -> Result<(String, RepositoryName), ProjectError> {
        let row: Option<(String, String)> = self
            .connection()?
            .query_row(
                "SELECT link_id,repository FROM obj_host_project_github WHERE project_id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (link_id, repository) = row.ok_or(ApiError(
            StatusCode::NOT_FOUND,
            "This project has no linked GitHub repository.",
        ))?;
        let repository = RepositoryName::parse(&repository).ok_or_else(ApiError::unavailable)?;
        Ok((link_id, repository))
    }

    fn record_fetch(
        &self,
        id: &str,
        link_id: &str,
        result: Result<Snapshot, FetchError>,
    ) -> Result<(), ProjectError> {
        let connection = self.connection()?;
        // The link ID prevents a late reply from updating a replaced or deleted link.
        let count = match result {
            Ok(snapshot) => connection.execute(
                "UPDATE obj_host_project_github SET snapshot=?3,fetch_error=NULL WHERE project_id=?1 AND link_id=?2",
                params![id, link_id, serde_json::to_string(&snapshot)?],
            )?,
            Err(error) => connection.execute(
                "UPDATE obj_host_project_github SET fetch_error=?3 WHERE project_id=?1 AND link_id=?2",
                params![id, link_id, serde_json::to_string(&error)?],
            )?,
        };
        if count == 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "The GitHub link changed during refresh.",
            )
            .into());
        }
        Ok(())
    }
}

pub async fn command(State(state): State<Shared>, request: Request) -> Response {
    match dispatch(&state, request).await {
        Ok(value) => Json(value).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn dispatch(state: &Shared, request: Request) -> Result<Value, ProjectError> {
    let headers = request.headers().clone();
    let projects = crate::routes::authorize_projects(state, &headers)?;
    let Json(input) = Json::<Command>::from_request(request, state)
        .await
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid Projects request."))?;
    match input {
        Command::List { query } => return Ok(serde_json::to_value(projects.list(&query)?)?),
        Command::Save { id, draft } => {
            let id = projects
                .catalog()
                .save(id.as_deref(), draft)
                .map_err(ProjectError::Catalog)?;
            return Ok(json!(id));
        }
        Command::Archive { id, archived } => projects
            .catalog()
            .set_archived(&id, archived)
            .map_err(ProjectError::Catalog)?,
        Command::Delete { id, confirmation } => projects
            .catalog()
            .delete(&id, &confirmation)
            .map_err(ProjectError::Catalog)?,
        Command::Link { id, repository } => {
            let repository = RepositoryName::parse(&repository).ok_or(ApiError(
                StatusCode::BAD_REQUEST,
                "Enter owner/repo or an HTTPS GitHub repository URL.",
            ))?;
            projects.link(&id, repository)?;
        }
        Command::Unlink { id } => projects.unlink(&id)?,
        Command::Refresh { id } => {
            let github = state.github.as_ref().ok_or_else(ApiError::unavailable)?;
            let _slot = github.refresh_slot.try_acquire().map_err(|_| {
                ApiError(
                    StatusCode::TOO_MANY_REQUESTS,
                    "A GitHub refresh is already running. Try again shortly.",
                )
            })?;
            let (link_id, name) = projects.linked_repository(&id)?;
            let result = github.fetch(&name).await;
            crate::routes::authorize_projects(state, &headers)?;
            projects.record_fetch(&id, &link_id, result)?;
        }
    }
    Ok(Value::Null)
}
