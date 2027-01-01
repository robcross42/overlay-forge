//! Owner-controlled, resident COMC listing watch. The browser profile stays in the window manager.
use crate::{profiles::ProfileService, AppState};
use hockey_comc_inventory::watch::{Acknowledgement, WatchDigest, WatchStore};
use serde::Serialize;
use std::{
    path::Path,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, WebviewWindow};

const INTERVAL: Duration = Duration::from_secs(3600);

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Idle,
    Running,
    NeedsSignIn,
    Paused,
    Complete,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    available: bool,
    connected: bool,
    enabled: bool,
    phase: Phase,
    scanned_pages: usize,
    last_scan_at: Option<String>,
    message: Option<String>,
}

impl Status {
    fn unavailable(message: Option<String>) -> Self {
        Self {
            available: false,
            connected: false,
            enabled: false,
            phase: Phase::Idle,
            scanned_pages: 0,
            last_scan_at: None,
            message,
        }
    }
}

struct Schedule {
    status: Status,
    due: Option<Instant>,
    cancelled: bool,
    manual: bool,
}

struct Watch {
    store: WatchStore,
    schedule: Mutex<Schedule>,
    wake: Condvar,
}

struct Availability(Option<String>);

impl Watch {
    fn new(store: WatchStore) -> Result<Self, String> {
        let last_scan_at = store.last_scan_at().map_err(|error| error.to_string())?;
        Ok(Self {
            store,
            schedule: Mutex::new(Schedule {
                status: Status {
                    available: true,
                    connected: false,
                    enabled: false,
                    phase: Phase::Idle,
                    scanned_pages: 0,
                    last_scan_at,
                    message: None,
                },
                due: None,
                cancelled: false,
                manual: false,
            }),
            wake: Condvar::new(),
        })
    }

    fn schedule(&self) -> Result<MutexGuard<'_, Schedule>, String> {
        self.schedule
            .lock()
            .map_err(|_| "COMC watch is unavailable.".into())
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        if enabled {
            return Err("Hourly COMC watch is disabled.".into());
        }
        let mut schedule = self.schedule()?;
        self.store
            .set_native_enabled(false)
            .map_err(|error| error.to_string())?;
        schedule.due = None;
        schedule.manual = false;
        schedule.cancelled = schedule.status.phase == Phase::Running;
        if !schedule.cancelled {
            schedule.status.phase = Phase::Paused;
            schedule.status.message = None;
        }
        self.wake.notify_one();
        Ok(())
    }

    fn scan_now(&self) -> Result<(), String> {
        let mut schedule = self.schedule()?;
        if schedule.status.phase == Phase::Running {
            return Err("A COMC scan is already running.".into());
        }
        schedule.due = Some(Instant::now());
        schedule.manual = true;
        self.wake.notify_one();
        Ok(())
    }

    fn wait_to_scan(&self) -> Option<bool> {
        let mut schedule = self.schedule().ok()?;
        loop {
            if let Some(due) = schedule.due {
                let wait = due.saturating_duration_since(Instant::now());
                if wait.is_zero() {
                    schedule.due = None;
                    schedule.cancelled = false;
                    schedule.status.phase = Phase::Running;
                    schedule.status.scanned_pages = 0;
                    schedule.status.message = None;
                    return Some(std::mem::take(&mut schedule.manual));
                }
                schedule = self.wake.wait_timeout(schedule, wait).ok()?.0;
            } else {
                schedule = self.wake.wait(schedule).ok()?;
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn run(&self, app: &AppHandle) {
        while let Some(manual) = self.wait_to_scan() {
            let result = self.collect(app, manual);
            let Ok(mut schedule) = self.schedule() else {
                break;
            };
            if schedule.cancelled {
                schedule.status.phase = Phase::Paused;
                schedule.status.message = None;
                if schedule.status.enabled {
                    schedule.due = Some(Instant::now());
                }
                continue;
            }
            match result {
                Ok(scan) => match self.store.observe(scan) {
                    Ok(receipt) => {
                        schedule.status.phase = Phase::Complete;
                        schedule.status.connected = true;
                        schedule.status.last_scan_at = Some(receipt.captured_at);
                        schedule.due = schedule.status.enabled.then(|| Instant::now() + INTERVAL);
                        use tauri::Emitter;
                        let _ = app.emit_to("main", "hockey-watch-updated", ());
                    }
                    Err(error) => self.pause(&mut schedule, Phase::Paused, error.to_string()),
                },
                Err(crate::windows::ComcPageError::NeedsSignIn) => self.pause(
                    &mut schedule,
                    Phase::NeedsSignIn,
                    "Sign in to COMC again inside Overlay Forge.".into(),
                ),
                Err(error) => self.pause(
                    &mut schedule, Phase::Paused,
                    error.into_message("Sign in to COMC again inside Overlay Forge."),
                ),
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn pause(&self, schedule: &mut Schedule, phase: Phase, mut message: String) {
        if self.store.set_native_enabled(false).is_err() {
            message.push_str(" The paused setting could not be saved.");
        }
        schedule.status.phase = phase;
        schedule.status.connected = false;
        schedule.status.enabled = false;
        schedule.status.message = Some(message);
        schedule.due = None;
    }

    #[cfg(target_os = "linux")]
    fn collect(
        &self,
        app: &AppHandle,
        manual: bool,
    ) -> Result<hockey_comc_inventory::watch::WatchScan, crate::windows::ComcPageError> {
        use crate::windows::ComcPageError;
        use hockey_comc_inventory::watch::WatchScan;
        let job = app.state::<crate::hockey_sync_job::HockeySyncJob>();
        let _guard = job.reserve_sales_probe().map_err(ComcPageError::Unavailable)?;
        let browser = app
            .state::<AppState>()
            .windows
            .open_comc_watch(app)
            .map_err(ComcPageError::Unavailable)?;
        let mut pages = Vec::with_capacity(WatchScan::PAGE_COUNT);
        for page in 1..=WatchScan::PAGE_COUNT {
            if self
                .schedule()
                .map_err(ComcPageError::Unavailable)?
                .cancelled
            {
                return Err(ComcPageError::Unavailable("Scan paused.".into()));
            }
            pages.push(browser.read_page(page as u8, manual)?);
            eprintln!("comc-watch verified page {page}/{}", WatchScan::PAGE_COUNT);
            self.schedule()
                .map_err(ComcPageError::Unavailable)?
                .status
                .scanned_pages = page;
        }
        Ok(WatchScan::from_pages(pages))
    }
}

#[cfg(target_os = "linux")]
fn store_directory(root: &Path) -> std::io::Result<std::path::PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let configured = std::env::var_os("OVERLAY_FORGE_COMC_WATCH_DIR").map(std::path::PathBuf::from);
    let directory = match configured {
        Some(path) if path.is_absolute() => path,
        Some(_) => {
            return Err(std::io::Error::other(
                "COMC watch directory must be an absolute path.",
            ))
        }
        None => {
            let path = root.join("comc-watch");
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            path
        }
    };
    let metadata = directory.symlink_metadata()?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
        return Err(std::io::Error::other(
            "COMC watch requires a private directory (chmod 700).",
        ));
    }
    directory.canonicalize()
}

pub fn initialize(app: &AppHandle, root: &Path) {
    #[cfg(target_os = "linux")]
    {
        let watch = store_directory(root)
            .map_err(|error| error.to_string())
            .and_then(|dir| Watch::new(WatchStore::new(dir.join("comc-market-watch.sqlite3"))));
        let watch = match watch {
            Ok(watch) => watch,
            Err(error) => {
                app.manage(Availability(Some(error)));
                return;
            }
        };
        let watch = Arc::new(watch);
        let worker = Arc::clone(&watch);
        let worker_app = app.clone();
        let result = std::thread::Builder::new()
            .name("comc-listing-watch".into())
            .spawn(move || {
                worker.run(&worker_app);
            });
        if result.is_err() {
            app.manage(Availability(Some(
                "Could not start the COMC watch worker.".into(),
            )));
        } else {
            app.manage(watch);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (app, root);
}

#[cfg(target_os = "linux")]
pub fn confirmed_sign_in(app: &AppHandle) {
    if let Some(watch) = app.try_state::<Arc<Watch>>() {
        if let Ok(mut schedule) = watch.schedule() {
            schedule.status.connected = true;
            if schedule.status.phase == Phase::NeedsSignIn {
                schedule.status.phase = Phase::Idle;
                schedule.status.message = None;
                schedule.status.scanned_pages = 0;
                if schedule.status.enabled {
                    schedule.due = Some(Instant::now() + INTERVAL);
                    watch.wake.notify_one();
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn reset_connection(app: &AppHandle) {
    if let Some(watch) = app.try_state::<Arc<Watch>>() {
        if let Ok(mut schedule) = watch.schedule() {
            schedule.status.connected = false;
            schedule.status.phase = Phase::NeedsSignIn;
            schedule.status.message = None;
            schedule.due = None;
            schedule.manual = false;
            watch.wake.notify_one();
        }
    }
}

fn owner<T>(
    window: &WebviewWindow,
    session_id: &str,
    operation: impl FnOnce(&AppHandle) -> Result<T, String>,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("The COMC watch is available in the main app only.".into());
    }
    let app = window.app_handle();
    let state = app.state::<AppState>();
    let _profile = ProfileService::require_admin(state.inner(), session_id)?;
    operation(app)
}

fn with_watch<T>(
    app: &AppHandle,
    operation: impl FnOnce(&Watch) -> Result<T, String>,
) -> Result<T, String> {
    let watch = app
        .try_state::<Arc<Watch>>()
        .ok_or("The native COMC watch is unavailable.")?;
    operation(watch.inner())
}

async fn run_for_owner<T: Send + 'static>(
    window: WebviewWindow,
    session_id: String,
    operation: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || owner(&window, &session_id, operation))
        .await
        .map_err(|_| "The native COMC watch is unavailable.".to_owned())?
}

fn status(app: &AppHandle) -> Result<Status, String> {
    if let Some(watch) = app.try_state::<Arc<Watch>>() {
        return Ok(watch.schedule()?.status.clone());
    }
    Ok(Status::unavailable(
        app.try_state::<Availability>().and_then(|state| state.0.clone()),
    ))
}

#[tauri::command]
pub fn hockey_watch_status(window: WebviewWindow, session_id: String) -> Result<Status, String> {
    owner(&window, &session_id, status)
}

#[cfg(target_os = "linux")]
#[derive(Serialize)]
pub(crate) struct RemoteConnectionStatus {
    #[serde(flatten)]
    status: Status,
    connecting: bool,
}

#[cfg(target_os = "linux")]
pub(crate) fn remote_connection_status(app: &AppHandle, session: &str) -> Result<RemoteConnectionStatus, String> {
    let state = app.state::<AppState>();
    let _profile = ProfileService::require_admin(&state, session)?;
    let mut status = status(app)?;
    let progress = state.windows.comc_sign_in_progress()?;
    if !status.connected && progress.message.is_some() {
        status.message = progress.message;
    }
    Ok(RemoteConnectionStatus { status, connecting: progress.connecting })
}

#[cfg(target_os = "linux")]
struct ConnectOptions {
    use_saved_password: bool,
    check_existing: bool,
    reset_session: bool,
    automatic: bool,
}

#[cfg(target_os = "linux")]
fn connect(app: &AppHandle, session: String, options: ConnectOptions) -> Result<(), String> {
    let state = app.state::<AppState>();
    {
        let _profile = ProfileService::require_admin(&state, &session)?;
        with_watch(app, |_| Ok(()))?;
    }
    let credentials = if options.use_saved_password {
        let host = state.database.ai_host_id()
            .map_err(|_| "Could not resolve the local credential identity.")?;
        let credentials = crate::comc_credentials::ComcCredentials::load(&host)?;
        // The user may sign out while the credential store is being accessed.
        drop(ProfileService::require_admin(&state, &session)?);
        Some((session, credentials))
    } else {
        None
    };
    let check_existing = options.check_existing && (credentials.is_none() || options.automatic);
    if options.reset_session {
        state.windows.reset_comc(app, credentials)
    } else {
        state.windows.show_comc(app, credentials, check_existing, options.automatic)
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn connect_remote(app: &AppHandle, session: String, reset_session: bool) -> Result<RemoteConnectionStatus, String> {
    let current = remote_connection_status(app, &session)?;
    if reset_session || (!current.status.connected && !current.connecting) {
        if reset_session {
            crate::hockey_sync_job::ensure_idle_for_connection_reset(app, &session)?;
        }
        let state = app.state::<AppState>();
        let retry = state.windows.comc_sign_in_progress()?.active;
        connect(app, session.clone(), ConnectOptions {
            use_saved_password: true,
            check_existing: !retry && !reset_session,
            reset_session,
            automatic: !retry && !reset_session,
        })?;
    }
    remote_connection_status(app, &session)
}

#[tauri::command]
pub async fn hockey_watch_connect(
    window: WebviewWindow,
    session_id: String,
    use_saved_password: Option<bool>,
    check_existing: Option<bool>,
    reset_session: Option<bool>,
    automatic: Option<bool>,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if window.label() != "main" {
            return Err("The COMC watch is available in the main app only.".into());
        }
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn_blocking(move || connect(&app, session_id, ConnectOptions {
            use_saved_password: use_saved_password.unwrap_or(false),
            check_existing: check_existing.unwrap_or(false),
            reset_session: reset_session.unwrap_or(false),
            automatic: automatic.unwrap_or(false),
        }))
        .await
        .map_err(|_| "Opening COMC sign-in was interrupted.".to_owned())?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, session_id, use_saved_password, check_existing, reset_session, automatic);
        Err("The native COMC watch is unavailable.".into())
    }
}

#[tauri::command]
pub async fn hockey_comc_remember_password(
    window: WebviewWindow,
    session_id: String,
) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        tauri::async_runtime::spawn_blocking(move || {
            owner(&window, &session_id, |_| Ok(()))?;
            let Some(credentials) = crate::comc_credentials::ComcCredentials::prompt()? else {
                return Ok(false);
            };
            owner(&window, &session_id, |app| {
                let host = app
                    .state::<AppState>()
                    .database
                    .ai_host_id()
                    .map_err(|_| "Could not resolve the local credential identity.")?;
                credentials.save(&host)?;
                Ok(true)
            })
        })
        .await
        .map_err(|_| "Saving the COMC password was interrupted.".to_owned())?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, session_id);
        Err("Saved COMC passwords are available on Ubuntu.".into())
    }
}

#[tauri::command]
pub async fn hockey_comc_forget_password(
    window: WebviewWindow,
    session_id: String,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        run_for_owner(window, session_id, |app| {
            let state = app.state::<AppState>();
            let host = state
                .database
                .ai_host_id()
                .map_err(|_| "Could not resolve the local credential identity.")?;
            crate::comc_credentials::ComcCredentials::forget(&host)?;
            state.windows.clear_pending_comc_password();
            Ok(())
        })
        .await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, session_id);
        Err("Saved COMC passwords are available on Ubuntu.".into())
    }
}

#[tauri::command]
pub fn hockey_watch_scan(window: WebviewWindow, session_id: String) -> Result<(), String> {
    owner(&window, &session_id, |app| with_watch(app, Watch::scan_now))
}

#[tauri::command]
pub async fn hockey_watch_set_enabled(
    window: WebviewWindow,
    session_id: String,
    enabled: bool,
) -> Result<(), String> {
    run_for_owner(window, session_id, move |app| {
        with_watch(app, |watch| watch.set_enabled(enabled))
    })
    .await
}

#[tauri::command]
pub async fn hockey_watch_digest(
    window: WebviewWindow,
    session_id: String,
) -> Result<WatchDigest, String> {
    run_for_owner(window, session_id, |app| {
        with_watch(app, |watch| {
            watch.store.digest().map_err(|error| error.to_string())
        })
    })
    .await
}

#[tauri::command]
pub async fn hockey_watch_ack(
    window: WebviewWindow,
    session_id: String,
    ids: Vec<i64>,
) -> Result<(), String> {
    run_for_owner(window, session_id, move |app| {
        with_watch(app, |watch| {
            let input = Acknowledgement::from_ids(ids);
            watch
                .store
                .acknowledge(input)
                .map_err(|error| error.to_string())
        })
    })
    .await
}
