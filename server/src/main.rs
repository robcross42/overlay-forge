mod browser_chatgpt;
mod config;
mod error;
mod hockey_inventory;
mod hockey_desktop;
mod hockey_research;
mod hockey_watch;
mod oauth;
mod projects;
mod repository;
mod routes;
mod security;
#[cfg(windows)]
mod windows_service_mode;
#[cfg(test)]
mod tests;

use config::{Config, GoogleClient};
use overlay_forge_admin_integrations::{github, local_llm};
use repository::{normalize_email, AccessRepository};
use std::{future::Future, path::{Path, PathBuf}, sync::Arc};

pub struct ServerState {
    config: Config,
    google: GoogleClient,
    repository: AccessRepository,
    media: overlay_forge_media_lib::runtime::MediaRuntime,
    local_llm: Option<local_llm::LocalLlm>,
    chatgpt: Option<browser_chatgpt::BrowserChatgpt>,
    hockey_inventory: Option<hockey_comc_inventory::Inventory>,
    hockey_market: hockey_inventory::MarketServices,
    hockey_research: hockey_research::ResearchJob,
    projects: Option<projects::BrowserProjects>,
    github: Option<github::GitHub>,
    http: reqwest::blocking::Client,
    attempts: oauth::Attempts,
    workers: Arc<tokio::sync::Semaphore>,
}
pub type Shared = Arc<ServerState>;

fn run() -> Result<(), String> {
    #[cfg(windows)]
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--windows-service") {
        return windows_service_mode::dispatch(std::env::args_os().skip(2));
    }
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--config") {
        return Err("Usage: overlay-forge-server --config PATH [serve | approve EMAIL | revoke EMAIL | list-access]".into());
    }
    let path = PathBuf::from(args.next().ok_or("Missing configuration path.")?);
    let (config, repository) = open_config(&path)?;
    let command = args.next().unwrap_or_else(|| "serve".into());
    match command.as_str() {
        "approve" | "revoke" => {
            let email = normalize_email(&args.next().ok_or("Missing email address.")?)
                .map_err(str::to_string)?;
            if args.next().is_some() {
                return Err("Unexpected command arguments.".into());
            }
            if command == "approve" {
                repository.approve(&email)
            } else {
                repository.revoke(&email)
            }
            .map_err(|_| "Could not update approval.")?;
            println!("Email approval updated.");
            return Ok(());
        }
        "list-access" => {
            if args.next().is_some() {
                return Err("Unexpected command arguments.".into());
            }
            for (email, approved, bound) in
                repository.list().map_err(|_| "Could not read approvals.")?
            {
                println!(
                    "{email}\t{}\t{}",
                    if approved { "approved" } else { "revoked" },
                    if bound {
                        "Google account pinned"
                    } else {
                        "not used yet"
                    }
                );
            }
            return Ok(());
        }
        "serve" if args.next().is_none() => {}
        _ => return Err("Unknown command or unexpected arguments.".into()),
    }
    serve(config, repository, || Ok(()), async {
        let _ = tokio::signal::ctrl_c().await;
    })
}

fn open_config(path: &Path) -> Result<(Config, AccessRepository), String> {
    let config = Config::load(path)?;
    private_data_directory(&config.data_dir)?;
    let repository = AccessRepository::new(&config.data_dir.join("browser-access.sqlite3"))
        .map_err(|_| "Could not open server access database.")?;
    Ok((config, repository))
}

fn serve(
    config: Config,
    repository: AccessRepository,
    ready: impl FnOnce() -> Result<(), String>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    if !config.frontend_dir.join("index.html").is_file() {
        return Err("Build the frontend and configure frontend_dir to its dist directory.".into());
    }
    let public_files = std::fs::canonicalize(&config.frontend_dir)
        .map_err(|_| "Could not resolve frontend directory.")?;
    for private_path in [&config.data_dir, &config.google_client_file] {
        let private_path = std::fs::canonicalize(private_path)
            .map_err(|_| "Could not resolve private server paths.")?;
        if private_path.starts_with(&public_files) {
            return Err(
                "Keep server data and Google credentials outside the frontend directory.".into(),
            );
        }
    }
    let google = config.google_client()?;
    let media_path = config.media_path();
    if let Some(parent) = media_path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| "Could not create Media data directory.")?;
    }
    if let Some(parent) = media_path.parent() {
        let parent =
            std::fs::canonicalize(parent).map_err(|_| "Could not resolve Media directory.")?;
        if parent.starts_with(&public_files) {
            return Err("Keep the Media database outside the frontend directory.".into());
        }
    }
    let media = overlay_forge_media_lib::runtime::MediaRuntime::new(media_path)
        .map_err(|_| "Could not open Media database.")?;
    let http = reqwest::blocking::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| "Could not initialize Google transport.")?;
    let local_llm = config
        .local_llm_owner_email
        .as_ref()
        .map(|_| local_llm::LocalLlm::new())
        .transpose()
        .map_err(|_| "Could not initialize local chat transport.")?;
    let projects = if config.projects_owner_email.is_some() {
        let path = config
            .projects_database
            .clone()
            .unwrap_or_else(|| config.data_dir.join("overlay-forge-projects.sqlite3"));
        let parent = path
            .parent()
            .and_then(|path| std::fs::canonicalize(path).ok())
            .ok_or("Could not resolve the Projects database directory.")?;
        if parent.starts_with(&public_files)
            || std::fs::canonicalize(&path).is_ok_and(|path| path.starts_with(&public_files))
        {
            return Err("Keep the Projects database outside the frontend directory.".into());
        }
        if config.projects_database.is_some() && !path.is_file() {
            return Err("The configured Projects database does not exist.".into());
        }
        #[cfg(unix)]
        if config.projects_database.is_some() {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)
                .map_err(|_| "Could not inspect the Projects database.")?
                .permissions()
                .mode();
            if mode & 0o077 != 0 {
                return Err("The configured Projects database must be private to the service user (chmod 600).".into());
            }
        }
        Some(
            projects::BrowserProjects::open(&path)
                .map_err(|_| "Could not open Projects database.")?,
        )
    } else {
        None
    };
    let github = config.browser_admin_email.as_ref().map(|_| github::GitHub::new())
        .transpose().map_err(|_| "Could not initialize GitHub transport.")?;
    let hockey_inventory = hockey_inventory::configure(&config, &public_files);
    let hockey_market = hockey_inventory::MarketServices::configure(&config, &public_files);
    let bind = config.bind;
    let chatgpt = config.browser_chatgpt
        .then(|| browser_chatgpt::BrowserChatgpt::new(bind.port(), &config.data_dir))
        .transpose()?;
    let state = Arc::new(ServerState {
        config,
        google,
        repository,
        media,
        local_llm,
        chatgpt,
        hockey_inventory,
        hockey_market,
        hockey_research: Default::default(),
        projects,
        github,
        http,
        attempts: oauth::Attempts::new(),
        workers: Arc::new(tokio::sync::Semaphore::new(8)),
    });
    let runtime = tokio::runtime::Runtime::new().map_err(|_| "Could not start server runtime.")?;
    let result = runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(bind)
            .await
            .map_err(|_| "Could not bind server; check whether the port is already in use.")?;
        ready()?;
        println!("Overlay Forge browser server listening on {bind}");
        axum::serve(listener, routes::router(state.clone()))
            .with_graceful_shutdown(shutdown)
            .await
            .map_err(|_| "Server stopped after a transport error.".into())
    });
    result
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn private_data_directory(path: &std::path::Path) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(path)
        .map_err(|_| "Could not create server data directory.")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata =
            std::fs::metadata(path).map_err(|_| "Could not inspect server data directory.")?;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err("Server data directory must be private to its owner (chmod 700).".into());
        }
    }
    Ok(())
}
