mod cli;
pub mod domain;
pub mod repository;
mod service;
pub use service::VaultService;

use crate::{profiles::ProfileService, AppState};
use domain::*;
use serde::Deserialize;
use tauri::{Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum VaultQuery {
    Status,
    Catalog {
        kind: ItemKind,
        search: String,
    },
    Reveal {
        reference: CredentialRef,
    },
    Sync,
    Lock,
    Binding {
        consumer: CredentialConsumer,
    },
    SaveBinding {
        consumer: CredentialConsumer,
        reference: Option<CredentialRef>,
    },
}

fn main_window(window: &WebviewWindow) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("Dashlane is currently Windows desktop only.".into());
    }
    if window.label() != "main" {
        return Err("Open Dashlane in the main administrator window.".into());
    }
    Ok(())
}

#[cfg(windows)]
pub async fn github_query(
    window: WebviewWindow,
    session_id: String,
    input: overlay_forge_admin_integrations::github::Query,
) -> Result<serde_json::Value, String> {
    main_window(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        use overlay_forge_admin_integrations::github;
        let state = window.state::<AppState>();
        let _profile = ProfileService::require_admin(&state, &session_id)?;
        let token = state.vault.resolve(&state.database, CredentialConsumer::GitHub)
            .map_err(|message| format!("{message} Open Dashlane to repair the GitHub binding or select direct credentials."))?;
        let bound;
        let direct;
        let provider = if let Some(token) = token {
            if token.trim().is_empty() || token.len() > 8192 || token.trim().chars().any(char::is_control) {
                return Err("The bound Dashlane field is not a valid API token. Select a field containing only the GitHub token.".into());
            }
            bound = github::GitHub::with_token(Some(zeroize::Zeroizing::new(token.trim().to_owned())))
                .map_err(|_| "GitHub is unavailable.")?;
            &bound
        } else {
            direct = window.try_state::<github::GitHub>().ok_or("GitHub is unavailable.")?;
            &*direct
        };
        tauri::async_runtime::block_on(provider.query(input)).map_err(|error| match error {
            github::QueryError::Invalid(message) => message.into(),
            github::QueryError::Unavailable => "GitHub is unavailable.".into(),
        })
    }).await.map_err(|_| "GitHub credential worker did not complete.")?
}

#[tauri::command]
pub async fn vault_query(
    window: WebviewWindow,
    session_id: String,
    input: VaultQuery,
) -> Result<serde_json::Value, String> {
    main_window(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = window.state::<AppState>();
        // Hold the profile guard through retrieval/mutation: sign-out cannot race secret delivery.
        let _profile = ProfileService::require_admin(&state, &session_id)?;
        state.vault.exclusive(|| {
            use serde_json::json;
            Ok(match input {
                VaultQuery::Status => json!(state.vault.status()?),
                VaultQuery::Catalog { kind, search } => {
                    json!(state.vault.catalog(kind, &search)?)
                }
                VaultQuery::Reveal { reference } => {
                    let value = state.vault.reveal(&reference)?;
                    json!({ "value": value.as_str() })
                }
                VaultQuery::Sync => {
                    state.vault.sync()?;
                    json!(null)
                }
                VaultQuery::Lock => {
                    state.vault.lock()?;
                    json!(null)
                }
                VaultQuery::Binding { consumer } => {
                    json!(repository::load(&state.database, consumer)?)
                }
                VaultQuery::SaveBinding {
                    consumer,
                    reference,
                } => {
                    state
                        .vault
                        .save_binding(&state.database, consumer, reference)?;
                    json!(null)
                }
            })
        })
    })
    .await
    .map_err(|_| "Dashlane worker did not complete.")?
}

#[tauri::command]
pub async fn vault_backup(window: WebviewWindow, session_id: String) -> Result<bool, String> {
    main_window(&window)?;
    {
        let state = window.state::<AppState>();
        let _profile = ProfileService::require_admin(&state, &session_id)?;
    }
    let selected = window
        .app_handle()
        .dialog()
        .file()
        .set_title("Save encrypted Dashlane CLI backup (not a DASH export)")
        .set_file_name(format!("dashlane-backup-{}.db", uuid::Uuid::new_v4()))
        .add_filter("Encrypted CLI vault backup", &["db"])
        .blocking_save_file();
    let Some(selected) = selected else {
        return Ok(false);
    };
    let path = selected
        .into_path()
        .map_err(|_| "Select a local backup destination.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = window.state::<AppState>();
        let _profile = ProfileService::require_admin(&state, &session_id)?;
        let root = window
            .app_handle()
            .path()
            .app_data_dir()
            .map_err(|_| "Private app data is unavailable.")?;
        state.vault.exclusive(|| state.vault.backup(&root, &path))?;
        Ok(true)
    })
    .await
    .map_err(|_| "Dashlane backup worker did not complete.")?
}
