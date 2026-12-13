use crate::{profiles::ProfileService, AppState};
use overlay_forge_admin_integrations::{github, local_llm};
use tauri::{AppHandle, Manager, WebviewWindow};

pub fn initialize(app: &AppHandle) {
    let github = std::env::var("OVERLAY_FORGE_GITHUB_TOKEN")
        .ok()
        .map(zeroize::Zeroizing::new)
        .or_else(|| private_github_token(app));
    if let Ok(provider) = github::GitHub::with_token(github) {
        app.manage(provider);
    }
    if let Ok(provider) = local_llm::LocalLlm::new() {
        app.manage(provider);
    }
}

#[cfg(target_os = "linux")]
fn private_github_token(app: &AppHandle) -> Option<zeroize::Zeroizing<String>> {
    use std::{fs, io::Read, os::unix::fs::PermissionsExt};

    let path = app
        .path()
        .config_dir()
        .ok()?
        .join("overlay-forge/providers.env");
    let metadata = fs::symlink_metadata(&path).ok()?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o077 != 0 || metadata.len() > 65_536
    {
        return None;
    }
    let mut text = zeroize::Zeroizing::new(String::new());
    fs::File::open(path)
        .ok()?
        .take(65_537)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() > 65_536 {
        return None;
    }
    let value = text.lines().rev().find_map(|line| {
        let (key, value) = line.trim().split_once('=')?;
        (key.trim() == "OVERLAY_FORGE_GITHUB_TOKEN").then(|| value.trim())
    })?;
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|value| value.strip_suffix('\''))
        })
        .unwrap_or(value);
    Some(zeroize::Zeroizing::new(value.to_owned()))
}

#[cfg(not(target_os = "linux"))]
fn private_github_token(_app: &AppHandle) -> Option<zeroize::Zeroizing<String>> {
    None
}

fn require_owner(window: &WebviewWindow, session_id: &str) -> Result<(), String> {
    if window.label() != "main" {
        return Err("This integration is available in the main app only.".into());
    }
    let state = window.state::<AppState>();
    ProfileService::require_admin(state.inner(), session_id).map(|_guard| ())
}

#[tauri::command]
pub async fn native_github_query(
    window: WebviewWindow,
    session_id: String,
    input: github::Query,
) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    {
        crate::vault::github_query(window, session_id, input).await
    }
    #[cfg(not(windows))]
    {
        require_owner(&window, &session_id)?;
        let provider = window
            .try_state::<github::GitHub>()
            .ok_or("GitHub is unavailable.")?;
        let result = provider.query(input).await.map_err(|error| match error {
            github::QueryError::Invalid(message) => message,
            github::QueryError::Unavailable => "GitHub is unavailable.",
        })?;
        require_owner(&window, &session_id)?;
        Ok(result)
    }
}

#[tauri::command]
pub async fn native_local_llm_chat(
    window: WebviewWindow,
    session_id: String,
    input: local_llm::ChatInput,
) -> Result<local_llm::ChatReply, String> {
    require_owner(&window, &session_id)?;
    let provider = window
        .try_state::<local_llm::LocalLlm>()
        .ok_or("Local LLM Chat is unavailable.")?;
    let result = provider.chat(input).await.map_err(|error| error.1)?;
    require_owner(&window, &session_id)?;
    Ok(result)
}
