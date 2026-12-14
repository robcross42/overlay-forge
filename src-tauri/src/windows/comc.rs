//! Native COMC session windows. The WebKit profile is shared by these two windows.
use super::{
    comc_trace::{self, ScanStepTrace},
    WindowKind, WindowManager,
};
use crate::{comc_credentials::ComcCredentials, profiles::ProfileService};
use hockey_comc_inventory::{
    catalog_index::CatalogPage, import::InventoryCapture, market::MarketView,
    sales::{SaleRow, SalesReadCheckpoint},
};
use javascriptcore::ValueExt;
use serde::Deserialize;
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent},
    AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use webkit2gtk::{
    glib, HardwareAccelerationPolicy, NetworkError, SettingsExt, URIResponseExt, WebResourceExt,
    WebViewExt,
};
use zeroize::Zeroizing;

const COMC_HOME: &str = "https://www.comc.com/";
const COMC_LOGIN: &str = "https://www.comc.com/Account/Login?ReturnURL=";
const COMC_IDENTITY_PATH: &str =
    "/comcb2c.onmicrosoft.com/b2c_1a_signup_signin/oauth2/v2.0/authorize";
const FILL_STATUS_EVENT: &str = "hockey-comc-password-fill-status";
const WATCH_URL: &str = "https://www.comc.com/Cards/Hockey,sr,_RC_SN";
const MARKET_PARSER: &str = include_str!("../../../modules/hockey-cards/src/comcMarketParser.mjs");
const INVENTORY_MANAGER: &str = "https://www.comc.com/Manage/Inventory";
const INVENTORY_PARSER: &str =
    include_str!("../../../modules/hockey-cards/src/comcInventoryCapture.mjs");
const RECENT_SALES_READER: &str =
    include_str!("../../../modules/hockey-cards/src/comcRecentSales.mjs");
const CATALOG_READER: &str =
    include_str!("../../../modules/hockey-cards/src/comcCatalogueReader.mjs");
const COMC_SCRIPT_WORLD: &str = "overlay-forge-comc-watch";
const CONNECTED_EVENT: &str = "hockey-watch-comc-connected";
const SIGN_IN_INTERRUPTED_EVENT: &str = "hockey-watch-comc-interrupted";
const PAGE_TIMEOUT: Duration = Duration::from_secs(30);
const SYNC_RECENT_SALES_PAGES: u16 = 5;
const VERIFICATION_TIMEOUT: Duration = Duration::from_secs(300);
const RECENT_SALES_VERIFICATION_TIMEOUT: Duration = Duration::from_secs(60);
const CARD_PAGE_TIMEOUT: &str = "The COMC card page did not respond in time.";
const RECENT_SALES_TIMEOUT: &str = "The COMC card opened, but reading Recent Sales timed out.";
const WATCH_VERIFICATION_EVENT: &str = "hockey-watch-comc-verification";

#[derive(Debug)]
pub enum ComcPageError {
    NeedsSignIn,
    Unavailable(String),
}

impl ComcPageError {
    fn unavailable(message: &str) -> Self {
        Self::Unavailable(message.into())
    }

    pub fn is_recent_sales_timeout(&self) -> bool {
        matches!(self, Self::Unavailable(message) if
            message == CARD_PAGE_TIMEOUT || message == RECENT_SALES_TIMEOUT)
    }

    pub fn is_initial_card_timeout(&self) -> bool {
        matches!(self, Self::Unavailable(message) if message == CARD_PAGE_TIMEOUT)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", untagged)]
enum PageResult {
    Capture {
        capture: Capture,
        #[serde(default, rename = "documentTiming")]
        document_timing: Option<[f64; 5]>,
    },
    InventoryError {
        messages: Vec<String>,
    },
    NeedsSignIn {
        #[serde(rename = "needsSignIn")]
        needs_sign_in: bool,
    },
    Failed {
        error: String,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Capture {
    Inventory(InventoryCapture),
    Market(MarketView),
    RecentSales(RecentSalesCapture),
    Catalog(CatalogPage),
    MarketSync(MarketSyncPage),
    OwnedCard(OwnedCard),
}

#[derive(Deserialize)]
pub struct RecentSalesCapture {
    pub sales: Vec<SaleRow>,
    pub pages: usize,
    #[serde(default)]
    pub head: Option<String>,
    #[serde(default)]
    pub unchanged: bool,
    #[serde(default)]
    pub incremental: bool,
    #[serde(default)]
    pub limited: bool,
}

#[derive(Deserialize)]
pub struct MarketSyncPage {
    pub market: MarketView,
    pub next: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnedCard {
    #[serde(rename = "ownedCardUrl")]
    url: Option<String>,
}

#[derive(Clone, Copy)]
enum CaptureKind {
    Watch { page: u8, manual: bool },
    Inventory { include_catalogue_links: bool },
    RecentSales,
    Catalog,
    MarketSync(u16),
    OwnedCard,
}

type PageReply = Result<Capture, ComcPageError>;

enum PageEvent {
    Complete(PageReply),
    Verification,
}

#[derive(Clone, Default)]
pub(super) struct PendingPage {
    request: Arc<Mutex<Option<PageRequest>>>,
    trace: comc_trace::ComcTrace,
}

#[derive(Clone, Default)]
pub(super) struct ComcSignInState {
    attempt: Arc<Mutex<ComcSignInAttempt>>,
    trace: comc_trace::ComcTrace,
}

#[derive(Default)]
struct ComcSignInAttempt {
    revision: u64,
    phase: SignInPhase,
    credentials: Option<(String, ComcCredentials)>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum SignInPhase {
    #[default]
    Idle,
    SigningIn,
    Checking,
}

struct PageRequest {
    url: Url,
    kind: CaptureKind,
    sales_checkpoint: Option<SalesReadCheckpoint>,
    evaluating: bool,
    verifying: bool,
    identity: Arc<()>,
    scan_trace: ScanStepTrace,
    send: mpsc::SyncSender<PageEvent>,
}

pub struct ComcWatchBrowser {
    window: WebviewWindow,
    pending: PendingPage,
    scan_trace: ScanStepTrace,
}

impl WindowManager {
    pub(crate) fn show_comc(
        &self,
        app: &AppHandle,
        credentials: Option<(String, ComcCredentials)>,
        check_existing: bool,
    ) -> Result<(), String> {
        let kind = WindowKind::ComcSignIn;
        let window = if let Some(window) = app.get_webview_window(kind.label()) {
            self.show(app, kind)?;
            window
        } else {
            let login = self.comc_sign_in.clone();
            let focus_for_manual_sign_in = credentials.is_none();
            let navigation_trace = login.trace.clone();
            let window = comc_builder(app, kind)?
                .visible(true)
                .focused(focus_for_manual_sign_in)
                .on_navigation(move |url| {
                    navigation_trace.navigation(
                        url,
                        url.as_str() == "about:blank"
                            || allowed_sign_in(url)
                            || comc_verification(url),
                    )
                })
                .on_page_load(move |window, load| {
                    if load.event() == PageLoadEvent::Finished {
                        if comc_site(load.url()) {
                            login.check(window, load.url().clone());
                        } else if comc_identity_form(load.url()) {
                            login.fill(window, load.url().clone());
                        }
                    }
                })
                .build()
                .map_err(|_| "Could not open the COMC sign-in window.")?;
            let sign_in = window.clone();
            let trace = self.comc_sign_in.trace.clone();
            window
                .with_webview(move |view| {
                    let page = view.inner();
                    trace.attach(&page);
                    page.connect_web_process_terminated(move |_, _| {
                        trace.end("WebKit process terminated");
                        let window = sign_in.clone();
                        glib::idle_add_local_once(move || {
                            if window.is_visible().unwrap_or(false) {
                                interrupt_sign_in(&window);
                            }
                        });
                    });
                })
                .map_err(|_| "Could not monitor the COMC sign-in window.")?;
            let sign_in = window.clone();
            window.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let window = sign_in.clone();
                    glib::idle_add_local_once(move || return_to_main(&window, false));
                }
            });
            window
        };
        let (phase, destination) = if check_existing {
            (SignInPhase::Checking, COMC_HOME)
        } else {
            (SignInPhase::SigningIn, COMC_LOGIN)
        };
        self.comc_sign_in.begin(phase, credentials)?;
        navigate_comc_view(&window, destination).map_err(|_| {
            self.comc_sign_in.reset();
            "Could not open the COMC sign-in page.".into()
        })
    }

    pub fn close_comc_sign_in(&self, app: &AppHandle) -> Result<(), String> {
        self.comc_sign_in.reset();
        let kind = WindowKind::ComcSignIn;
        if app.get_webview_window(kind.label()).is_some() {
            self.hide(app, kind)?;
        }
        Ok(())
    }

    pub(crate) fn clear_pending_comc_password(&self) {
        if let Ok(mut login) = self.comc_sign_in.attempt.lock() {
            login.credentials.take();
        }
    }

    pub fn open_comc_watch(&self, app: &AppHandle) -> Result<ComcWatchBrowser, String> {
        let kind = WindowKind::ComcWatch;
        let pending = self.comc_watch_pending.clone();
        if let Some(window) = app.get_webview_window(kind.label()) {
            return Ok(ComcWatchBrowser {
                window,
                pending,
                scan_trace: ScanStepTrace::default(),
            });
        }
        let navigation = pending.clone();
        let finished = pending.clone();
        let window = comc_builder(app, kind)?
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .on_navigation(move |url| navigation.allow(url))
            .on_page_load(move |window, load| finished.capture(window, load.url(), load.event()))
            .build()
            .map_err(|_| "Could not open the COMC background window.")?;
        let monitor = pending.clone();
        window
            .with_webview(move |view| {
                let page = view.inner();
                if ScanStepTrace::enabled() {
                    monitor.trace.attach_scan(&page, COMC_SCRIPT_WORLD);
                }
                let crashed = monitor.clone();
                page.connect_web_process_terminated(move |_, _| {
                    crashed.interrupt();
                });
                page.connect_load_failed(move |_, _, uri, error| {
                    if !error.matches(NetworkError::Cancelled) {
                        monitor.load_failed(uri);
                    }
                    false
                });
            })
            .map_err(|_| "Could not monitor the COMC background window.")?;
        let close = pending.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                close.cancel_verification();
            }
        });
        Ok(ComcWatchBrowser {
            window,
            pending,
            scan_trace: ScanStepTrace::default(),
        })
    }

    fn show_comc_verification(&self, app: &AppHandle) -> Result<(), String> {
        self.show(app, WindowKind::ComcWatch)?;
        eprintln!("comc-watch waiting for user verification");
        let _ = app.emit_to(WindowKind::Main.label(), WATCH_VERIFICATION_EVENT, true);
        Ok(())
    }

    fn close_comc_verification(&self, app: &AppHandle) {
        if self.hide(app, WindowKind::ComcWatch).is_ok() {
            let _ = self.show(app, WindowKind::Main);
        }
        let _ = app.emit_to(WindowKind::Main.label(), WATCH_VERIFICATION_EVENT, false);
    }
}

fn comc_identity_form(url: &Url) -> bool {
    allowed_sign_in(url)
        && url.host_str() == Some("signin.comc.com")
        && url.path().eq_ignore_ascii_case(COMC_IDENTITY_PATH)
}

fn comc_verification(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("challenges.cloudflare.com")
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.path().starts_with("/cdn-cgi/challenge-platform/")
}

impl ComcSignInState {
    fn begin(
        &self,
        phase: SignInPhase,
        credentials: Option<(String, ComcCredentials)>,
    ) -> Result<(), String> {
        let mut attempt = self.attempt.lock().map_err(|_| "The COMC sign-in is busy.")?;
        self.trace.end("replaced");
        if phase == SignInPhase::SigningIn {
            self.trace.begin();
        }
        attempt.revision += 1;
        attempt.phase = phase;
        attempt.credentials = credentials;
        Ok(())
    }

    fn reset(&self) {
        if let Ok(mut attempt) = self.attempt.lock() {
            self.trace.end("closed or reset");
            attempt.revision += 1;
            attempt.phase = SignInPhase::Idle;
            attempt.credentials = None;
        }
    }

    fn check(&self, window: WebviewWindow, url: Url) {
        if !window.is_visible().unwrap_or(false) {
            return;
        }
        let Ok(attempt) = self.attempt.lock() else {
            return;
        };
        let (phase, revision) = (attempt.phase, attempt.revision);
        drop(attempt);
        if phase == SignInPhase::Idle {
            return;
        }
        let login = self.clone();
        check_sign_in(window, url, move |window| login.confirm(window, revision));
    }

    fn confirm(&self, window: &WebviewWindow, revision: u64) {
        let Ok(mut attempt) = self.attempt.lock() else {
            return;
        };
        if attempt.revision != revision {
            return;
        }
        match attempt.phase {
            SignInPhase::SigningIn => {
                attempt.revision += 1;
                attempt.phase = SignInPhase::Checking;
                attempt.credentials = None;
                drop(attempt);
                self.trace.mark("sign-in accepted; checking session");
                if navigate_comc_view(window, COMC_HOME).is_err() {
                    interrupt_sign_in(window);
                }
            }
            SignInPhase::Checking => {
                drop(attempt);
                self.trace.end("signed-in session confirmed");
                return_to_main(window, true);
            }
            SignInPhase::Idle => {}
        }
    }

    fn fill(&self, window: WebviewWindow, url: Url) {
        if !window.is_visible().unwrap_or(false) {
            return;
        }
        let Some((session, credentials)) = self
            .attempt
            .lock()
            .ok()
            .and_then(|mut pending| pending.credentials.take())
        else {
            return;
        };
        let Ok(values) = serde_json::to_string(&credentials).map(Zeroizing::new) else {
            return;
        };
        let script = Zeroizing::new(format!(
            "if (location.origin !== 'https://signin.comc.com' ||
                location.pathname.toLowerCase() !== '{COMC_IDENTITY_PATH}') return false;
             const saved = {values};
             for (let attempt = 0; attempt < 20; attempt++) {{
                 const password = document.querySelector('input[type=password]#password, input[type=password][name=password]');
                 const form = password?.closest('form') ?? password?.closest('.localAccount');
                 const username = form?.querySelector('input#signInName, input#logonIdentifier, input#email, input[type=email]');
                 if (username && password && !username.disabled && !password.disabled
                     && username.getClientRects().length && password.getClientRects().length) {{
                     username.value = saved.username;
                     password.value = saved.password;
                     for (const field of [username, password]) {{
                         field.dispatchEvent(new Event('input', {{ bubbles: true }}));
                         field.dispatchEvent(new Event('change', {{ bubbles: true }}));
                     }}
                     const submit = form.querySelector('#next, button[type=submit], input[type=submit]');
                     if (submit && !submit.disabled && submit.getClientRects().length) {{
                         await new Promise(resolve => setTimeout(resolve, 100));
                         submit.click();
                         return true;
                     }}
                     return false;
                 }}
                 await new Promise(resolve => setTimeout(resolve, 250));
             }}
             return false;",
            values = values.as_str(),
        ));
        let app = window.app_handle().clone();
        let _ = window.with_webview(move |view| {
            let page = view.inner();
            let state = app.state::<crate::AppState>();
            if page.uri().as_deref() != Some(url.as_str())
                || ProfileService::require_admin(&state, &session).is_err()
            {
                return;
            }
            page.call_async_javascript_function(
                &script,
                None,
                Some(COMC_SCRIPT_WORLD),
                None,
                None::<&webkit2gtk::gio::Cancellable>,
                move |result| {
                    let message = if result.is_ok_and(|value| value.is_boolean() && value.to_boolean()) {
                        "Saved COMC sign-in submitted. Complete any security verification in the COMC window."
                    } else {
                        "Could not submit the saved COMC sign-in. Review the COMC window and continue there."
                    };
                    let _ = app.emit_to(WindowKind::Main.label(), FILL_STATUS_EVENT, message);
                },
            );
        });
    }
}

fn navigate_comc_view(window: &WebviewWindow, url: &str) -> tauri::Result<()> {
    let uri = url.to_owned();
    window.with_webview(move |view| {
        let page = view.inner();
        if let Some(settings) = page.settings() {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        }
        page.load_uri(&uri);
    })
}

fn check_sign_in(
    window: WebviewWindow,
    url: Url,
    confirmed: impl FnOnce(&WebviewWindow) + Send + 'static,
) {
    let Some(script) = comc_script("isComcSignedIn(document, location)") else {
        return;
    };
    let sign_in = window.clone();
    let _ = window.with_webview(move |view| {
        let page = view.inner();
        if page.uri().as_deref() != Some(url.as_str()) {
            return;
        }
        let current_page = page.clone();
        page.evaluate_javascript(
            &script,
            Some(COMC_SCRIPT_WORLD),
            None,
            None::<&webkit2gtk::gio::Cancellable>,
            move |result| {
                if result.is_ok_and(|value| value.is_boolean() && value.to_boolean()) {
                    glib::idle_add_local_once(move || {
                        if current_page.uri().as_deref() == Some(url.as_str()) {
                            confirmed(&sign_in);
                        }
                    });
                }
            },
        );
    });
}

fn interrupt_sign_in(window: &WebviewWindow) {
    return_to_main(window, false);
    let _ = window
        .app_handle()
        .emit_to(WindowKind::Main.label(), SIGN_IN_INTERRUPTED_EVENT, ());
}

fn return_to_main(window: &WebviewWindow, connected: bool) {
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    let app = window.app_handle();
    let manager = &app.state::<crate::AppState>().windows;
    if manager.close_comc_sign_in(app).is_ok() {
        let _ = manager.show(app, WindowKind::Main);
        if connected {
            crate::hockey_watch::confirmed_sign_in(app);
            let _ = app.emit_to(WindowKind::Main.label(), CONNECTED_EVENT, ());
        }
    }
}

fn comc_script(expression: &str) -> Option<String> {
    let (parser, _) = MARKET_PARSER.rsplit_once("\nexport ")?;
    Some(format!("(() => {{ {parser}\nreturn {expression}; }})()"))
}

fn recent_sales_script(source: &str, checkpoint: Option<&SalesReadCheckpoint>) -> String {
    let (inventory, _) = INVENTORY_PARSER
        .rsplit_once("\nexport ")
        .unwrap_or_default();
    let (_, reader) = RECENT_SALES_READER.split_once('\n').unwrap_or_default();
    let (reader, _) = reader.rsplit_once("\nexport ").unwrap_or_default();
    let source = serde_json::to_string(source).expect("serializing a string cannot fail");
    let max_pages = if checkpoint.is_some() {
        SYNC_RECENT_SALES_PAGES.to_string()
    } else {
        "salesPageLimit".to_owned()
    };
    let checkpoint = serde_json::to_string(&checkpoint).expect("serializing a sales checkpoint cannot fail");
    let signed_in = comc_script("isComcSignedIn(document, location)").unwrap_or_default();
    format!(
        "const {{parseComcHtml, visibleText}} = (() => {{
            {inventory}
            return {{parseComcHtml, visibleText}};
        }})();
        {reader}
        if (document.readyState === 'loading') {{
            await new Promise(resolve => document.addEventListener(
                'DOMContentLoaded', resolve, {{ once: true }}));
        }}
        if (!({signed_in})) {{
            return {{needsSignIn: true}};
        }}
        try {{
            return {{capture: await readAllRecentSales(document, {source}, {checkpoint}, {max_pages})}};
        }} catch (error) {{
            return {{error: error instanceof TypeError
                ? 'The Recent Sales request failed or redirected. Check COMC sign-in.'
                : error.message}};
        }}"
    )
}

fn catalog_script() -> String {
    let (inventory, _) = INVENTORY_PARSER
        .rsplit_once("\nexport ")
        .unwrap_or_default();
    let (_, reader) = CATALOG_READER.split_once('\n').unwrap_or_default();
    let (reader, _) = reader.rsplit_once("\nexport ").unwrap_or_default();
    let signed_in = comc_script("isComcSignedIn(document, location)").unwrap_or_default();
    format!(
        "const {{parseComcHtml, visibleText}} = (() => {{ {inventory}
            return {{parseComcHtml, visibleText}};
        }})();
        {reader}
        if (document.readyState === 'loading') {{
            await new Promise(resolve => document.addEventListener('DOMContentLoaded', resolve, {{once:true}}));
        }}
        if (!({signed_in})) return {{needsSignIn:true}};
        try {{ return {{capture: await readAllItemsCatalog(document, location.href)}}; }}
        catch (error) {{ return {{error: error instanceof Error ? error.message : 'COMC catalogue read failed.'}}; }}"
    )
}

fn comc_builder(
    app: &AppHandle,
    kind: WindowKind,
) -> Result<WebviewWindowBuilder<'_, tauri::Wry, AppHandle>, String> {
    let url = Url::parse("about:blank").map_err(|_| "COMC browser window is unavailable.")?;
    Ok(
        WebviewWindowBuilder::new(app, kind.label(), WebviewUrl::External(url))
            .title("Overlay Forge · COMC")
            .inner_size(1100., 800.)
            .data_directory(private_profile(app)?)
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .on_download(|_, _| false),
    )
}

fn private_profile(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|_| "COMC app data is unavailable.")?
        .join("comc-watch-browser");
    if let Err(error) = fs::DirBuilder::new().mode(0o700).create(&directory) {
        if error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err("Could not open the private COMC browser profile.".into());
        }
    }
    let metadata = fs::symlink_metadata(&directory)
        .map_err(|_| "Could not verify the private COMC browser profile.")?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
        return Err("The COMC browser profile must be a private local directory.".into());
    }
    Ok(directory)
}

fn allowed_sign_in(url: &Url) -> bool {
    url.scheme() == "https"
        && matches!(url.host_str(), Some("www.comc.com" | "signin.comc.com"))
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
}

fn comc_site(url: &Url) -> bool {
    allowed_sign_in(url) && url.host_str() == Some("www.comc.com")
}

fn sign_in_page(url: &Url) -> bool {
    allowed_sign_in(url)
        && (url.host_str() == Some("signin.comc.com") || url.path() == "/Account/Login")
}

impl ComcWatchBrowser {
    /// Must be called on the watch worker. WebKit callbacks run on the UI thread.
    pub fn read_page(&self, number: u8, manual: bool) -> Result<MarketView, ComcPageError> {
        if !(1..=10).contains(&number) {
            return Err(ComcPageError::unavailable("Invalid COMC watch page."));
        }
        let destination = if number == 1 {
            WATCH_URL.to_owned()
        } else {
            format!("{WATCH_URL},p{number}")
        };
        match self.read(
            &destination,
            CaptureKind::Watch {
                page: number,
                manual,
            },
            PAGE_TIMEOUT,
        )? {
            Capture::Market(market) => Ok(market),
            _ => Err(ComcPageError::unavailable("Invalid COMC watch response.")),
        }
    }

    pub(crate) fn with_scan_trace(mut self, trace: &ScanStepTrace) -> Self {
        self.scan_trace = trace.clone();
        self
    }

    pub fn read_inventory(&self, include_catalogue_links: bool) -> Result<InventoryCapture, ComcPageError> {
        // Allow the initial page load and the existing 90-second bounded inventory scan.
        match self.read(
            INVENTORY_MANAGER,
            CaptureKind::Inventory { include_catalogue_links },
            Duration::from_secs(125),
        )? {
            Capture::Inventory(inventory) => Ok(inventory),
            _ => Err(ComcPageError::unavailable(
                "Invalid COMC inventory response.",
            )),
        }
    }

    pub fn read_recent_sales(&self, source: &str) -> Result<RecentSalesCapture, ComcPageError> {
        self.refresh_recent_sales(source, None)
    }

    pub fn refresh_recent_sales(
        &self,
        source: &str,
        checkpoint: Option<SalesReadCheckpoint>,
    ) -> Result<RecentSalesCapture, ComcPageError> {
        match self.read_with_checkpoint(
            source,
            CaptureKind::RecentSales,
            Duration::from_secs(1230),
            checkpoint,
        )? {
            Capture::RecentSales(sales) => Ok(sales),
            _ => Err(ComcPageError::unavailable(
                "Invalid COMC Recent Sales response.",
            )),
        }
    }

    pub fn read_catalog_page(&self, source: &str) -> Result<CatalogPage, ComcPageError> {
        match self.read(source, CaptureKind::Catalog, Duration::from_secs(60))? {
            Capture::Catalog(page) => Ok(page),
            _ => Err(ComcPageError::unavailable("Invalid COMC catalogue response.")),
        }
    }

    pub fn read_recently_added(&self, page: u16) -> Result<MarketSyncPage, ComcPageError> {
        let mut url = "https://www.comc.com/Cards/Hockey,sr".to_owned();
        if page > 1 {
            url.push_str(&format!(",p{page}"));
        }
        match self.read(&url, CaptureKind::MarketSync(page), PAGE_TIMEOUT)? {
            Capture::MarketSync(result) => Ok(result),
            _ => Err(ComcPageError::unavailable("Invalid COMC Recently Added response.")),
        }
    }

    pub fn resolve_owned_card(&self, item_id: &str) -> Result<Option<String>, ComcPageError> {
        if item_id.is_empty() || item_id.len() > 20 || !item_id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ComcPageError::unavailable("Invalid COMC item ID."));
        }
        let url = format!("https://www.comc.com/item/{item_id}");
        match self.read(&url, CaptureKind::OwnedCard, PAGE_TIMEOUT)? {
            Capture::OwnedCard(result) => Ok(result.url),
            _ => Err(ComcPageError::unavailable("Invalid COMC owned card response.")),
        }
    }

    fn read(&self, destination: &str, kind: CaptureKind, timeout: Duration) -> PageReply {
        self.read_with_checkpoint(destination, kind, timeout, None)
    }

    fn read_with_checkpoint(
        &self,
        destination: &str,
        kind: CaptureKind,
        timeout: Duration,
        sales_checkpoint: Option<SalesReadCheckpoint>,
    ) -> PageReply {
        let url = Url::parse(destination)
            .map_err(|_| ComcPageError::unavailable("Invalid COMC page."))?;
        let (send, receive) = mpsc::sync_channel(2);
        {
            let mut pending = self
                .pending
                .request
                .lock()
                .map_err(|_| ComcPageError::unavailable("The COMC browser is unavailable."))?;
            if pending.is_some() {
                return Err(ComcPageError::unavailable("The COMC browser is busy."));
            }
            self.pending.trace.begin_scan(&self.scan_trace);
            *pending = Some(PageRequest {
                url: url.clone(),
                kind,
                sales_checkpoint,
                evaluating: false,
                verifying: false,
                identity: Arc::new(()),
                scan_trace: self.scan_trace.clone(),
                send,
            });
        }
        self.scan_trace.log(format_args!("navigation_requested"));
        let result = navigate_comc_view(&self.window, url.as_str())
            .map_err(|_| ComcPageError::unavailable("Could not navigate to the COMC page."))
            .and_then(|()| {
                let load_timeout = timeout.min(PAGE_TIMEOUT);
                let (verification_timeout, verification_error) = if matches!(kind, CaptureKind::RecentSales) {
                    (
                        RECENT_SALES_VERIFICATION_TIMEOUT,
                        "COMC automatic security verification did not finish within 60 seconds. This card remains pending; retry the index later.",
                    )
                } else {
                    (
                        VERIFICATION_TIMEOUT,
                        "COMC verification did not finish. Run Scan now to try again.",
                    )
                };
                receive
                    .recv_timeout(load_timeout)
                    .or_else(|error| {
                        if error == mpsc::RecvTimeoutError::Timeout
                            && load_timeout < timeout
                            && self.pending.is_evaluating()
                        {
                            receive.recv_timeout(timeout - load_timeout)
                        } else {
                            Err(error)
                        }
                    })
                    .map_err(|error| {
                        self.scan_trace.log(format_args!("reader_wait_ended reason={error:?}"));
                        self.pending.timeout(&kind)
                    })
                    .and_then(|event| match event {
                        PageEvent::Complete(reply) => reply,
                        PageEvent::Verification => {
                            self.scan_trace.log(format_args!("verification_wait timeout_ms={}", verification_timeout.as_millis()));
                            match receive.recv_timeout(verification_timeout) {
                                Ok(PageEvent::Complete(reply)) => reply,
                                _ => {
                                    self.scan_trace.log(format_args!("verification_timeout"));
                                    Err(ComcPageError::unavailable(verification_error))
                                }
                            }
                        }
                    })
            });
        let verification_visible = self
            .pending
            .request
            .lock()
            .ok()
            .and_then(|mut pending| {
                self.pending.trace.end_scan();
                pending.take()
            })
            .is_some_and(|request| request.verifying && !matches!(request.kind, CaptureKind::RecentSales));
        if verification_visible {
            let app = self.window.app_handle();
            app.state::<crate::AppState>()
                .windows
                .close_comc_verification(app);
        }
        result
    }
}

impl PendingPage {
    fn allow(&self, url: &Url) -> bool {
        if url.as_str() == "about:blank" || sign_in_page(url) {
            return true;
        }
        // WebKit's navigation policy can also see frame navigations. Reject unfamiliar
        // URLs here and classify failures using the completed top-level load only.
        self.request.lock().ok().is_some_and(|pending| {
            pending.as_ref().is_some_and(|request| {
                &request.url == url
                    || (matches!(request.kind, CaptureKind::Catalog | CaptureKind::OwnedCard)
                        && comc_site(url) && url.path().starts_with("/Cards/"))
                    || (matches!(request.kind,
                        CaptureKind::Watch { manual: true, .. }
                            | CaptureKind::Catalog
                            | CaptureKind::RecentSales | CaptureKind::MarketSync(_) | CaptureKind::OwnedCard)
                        && comc_verification(url))
            })
        })
    }

    fn cancel_verification(&self) {
        if let Ok(pending) = self.request.lock() {
            if let Some(request) = pending.as_ref().filter(|request| request.verifying) {
                let _ =
                    request
                        .send
                        .try_send(PageEvent::Complete(Err(ComcPageError::unavailable(
                            "COMC verification was closed. The scan was stopped.",
                        ))));
            }
        }
    }

    fn show_verification(&self, app: &AppHandle, identity: &Arc<()>) {
        let Ok(mut pending) = self.request.lock() else {
            return;
        };
        let Some(request) = pending
            .as_mut()
            .filter(|request| Arc::ptr_eq(&request.identity, identity))
        else {
            return;
        };
        request.evaluating = false;
        if request.verifying {
            return;
        }
        request.verifying = true;
        let send = request.send.clone();
        let background_verification = matches!(request.kind, CaptureKind::RecentSales);
        drop(pending);
        let event = if background_verification {
            PageEvent::Verification
        } else {
            match app
                .state::<crate::AppState>()
                .windows
                .show_comc_verification(app)
            {
                Ok(()) => PageEvent::Verification,
                Err(message) => PageEvent::Complete(Err(ComcPageError::Unavailable(message))),
            }
        };
        let _ = send.try_send(event);
    }

    fn interrupt(&self) {
        if let Ok(pending) = self.request.lock() {
            if let Some(request) = pending.as_ref() {
                let _ =
                    request
                        .send
                        .try_send(PageEvent::Complete(Err(ComcPageError::unavailable(
                            "The COMC browser stopped during the scan. Reconnect and try again.",
                        ))));
            }
        }
    }

    fn load_failed(&self, uri: &str) {
        if let Ok(pending) = self.request.lock() {
            if let Some(request) = pending.as_ref() {
                if request.url.as_str() == uri {
                    let message = match request.kind {
                        CaptureKind::Inventory { .. } => "The COMC Inventory Manager page could not load. Try reconnecting to COMC.",
                        CaptureKind::RecentSales => "The COMC card page could not load. Check its URL and COMC sign-in.",
                        CaptureKind::Watch { .. } => "The COMC watch page could not load.",
                        CaptureKind::Catalog => "The COMC catalogue page could not load.",
                        CaptureKind::MarketSync(_) => "The COMC Recently Added page could not load.",
                        CaptureKind::OwnedCard => "The owned COMC item could not load.",
                    };
                    let _ = request.send.try_send(PageEvent::Complete(Err(
                        ComcPageError::unavailable(message),
                    )));
                }
            }
        }
    }

    fn is_evaluating(&self) -> bool {
        self.request
            .lock()
            .ok()
            .is_some_and(|pending| pending.as_ref().is_some_and(|request| request.evaluating))
    }

    fn timeout(&self, kind: &CaptureKind) -> ComcPageError {
        let message = match kind {
            CaptureKind::Inventory { .. } if self.is_evaluating() => {
                "COMC Inventory Manager opened, but the inventory read timed out. Try refreshing again."
            }
            CaptureKind::Inventory { .. } => {
                "COMC Inventory Manager did not respond in time. Try reconnecting to COMC."
            }
            CaptureKind::RecentSales if self.is_evaluating() => {
                RECENT_SALES_TIMEOUT
            }
            CaptureKind::RecentSales => CARD_PAGE_TIMEOUT,
            CaptureKind::Watch { .. } => "COMC did not finish loading. Check your connection and try again.",
            CaptureKind::Catalog => "COMC catalogue did not finish loading. Check your connection and try again.",
            CaptureKind::MarketSync(_) => "COMC Recently Added did not finish loading.",
            CaptureKind::OwnedCard => "The owned COMC item did not finish loading.",
        };
        ComcPageError::unavailable(message)
    }

    fn capture(&self, window: WebviewWindow, url: &Url, event: PageLoadEvent) {
        let Ok(mut pending) = self.request.lock() else {
            return;
        };
        let Some(request) = pending.as_mut() else {
            return;
        };
        let capture_event = match request.kind {
            // A committed document can be read before unrelated images finish loading.
            CaptureKind::Inventory { .. } | CaptureKind::RecentSales | CaptureKind::Catalog => PageLoadEvent::Started,
            CaptureKind::Watch { .. } | CaptureKind::MarketSync(_) | CaptureKind::OwnedCard => PageLoadEvent::Finished,
        };
        let can_read = event == capture_event;
        let interactive_read = matches!(request.kind,
            CaptureKind::Watch { manual: true, .. }
                | CaptureKind::Catalog
                | CaptureKind::RecentSales | CaptureKind::MarketSync(_) | CaptureKind::OwnedCard);
        if !(can_read || interactive_read && event == PageLoadEvent::Started) {
            return;
        }
        if sign_in_page(url) {
            let _ = request
                .send
                .try_send(PageEvent::Complete(Err(ComcPageError::NeedsSignIn)));
            return;
        }
        if (&request.url != url && !(matches!(request.kind, CaptureKind::Catalog | CaptureKind::OwnedCard)
            && comc_site(url) && url.path().starts_with("/Cards/"))) || request.evaluating {
            return;
        }
        request.evaluating = can_read;
        let expected_url = url.clone();
        let kind = request.kind;
        let scan_trace = request.scan_trace.clone();
        let sales_checkpoint = request.sales_checkpoint.clone();
        let identity = request.identity.clone();
        let send = request.send.clone();
        let on_dispatch_error = send.clone();
        let pending_page = self.clone();
        let app = window.app_handle().clone();
        drop(pending);
        if window
            .with_webview(move |webview| {
                let webview = webview.inner();
                if webview.uri().as_deref() != Some(expected_url.as_str()) {
                    if can_read {
                        let _ = send.try_send(PageEvent::Complete(Err(ComcPageError::unavailable(
                            "COMC changed the active page.",
                        ))));
                    }
                    return;
                }
                let response = webview.main_resource().and_then(|resource| resource.response());
                if response.as_ref().and_then(|response| response.http_headers())
                    .and_then(|headers| headers.one("cf-mitigated"))
                    .is_some_and(|value| value.eq_ignore_ascii_case("challenge"))
                {
                    if interactive_read {
                        scan_trace.log(format_args!("verification_detected"));
                        pending_page.show_verification(&app, &identity);
                    } else {
                        let _ = send.try_send(PageEvent::Complete(Err(ComcPageError::unavailable(
                            "COMC requires security verification. Use Connect COMC to complete it before trying again.",
                        ))));
                    }
                    return;
                }
                if !can_read {
                    return;
                }
                if !matches!(kind, CaptureKind::Watch { .. }) {
                    if let Some(status) = response
                        .map(|response| response.status_code())
                        .filter(|status| *status >= 400)
                    {
                        if matches!(kind, CaptureKind::OwnedCard) && matches!(status, 404 | 410) {
                            let _ = send.try_send(PageEvent::Complete(Ok(Capture::OwnedCard(OwnedCard { url: None }))));
                            return;
                        }
                        let page = match kind {
                            CaptureKind::Inventory { .. } => "Inventory Manager",
                            CaptureKind::Catalog => "catalogue page (initial GET)",
                            _ => "card page (initial GET)",
                        };
                        let _ = send.try_send(PageEvent::Complete(Err(ComcPageError::Unavailable(format!(
                            "COMC {page} returned HTTP {status}."
                        )))));
                        return;
                    }
                }
                let maximum = if matches!(kind, CaptureKind::Inventory { .. }) {
                    24 * 1024 * 1024
                } else {
                    1024 * 1024
                };
                scan_trace.log(format_args!("parser_started"));
                let result_trace = scan_trace.clone();
                let handle_result = move |result: Result<javascriptcore::Value, glib::Error>| {
                    let response = result
                        .ok()
                        .and_then(|value| value.to_json(0))
                        .filter(|json| json.len() <= maximum)
                        .and_then(|json| serde_json::from_str::<PageResult>(&json).ok());
                    let reply = match response {
                        Some(PageResult::Capture { capture, document_timing }) => {
                            if let Some([response_start, response_end, interactive, dom_ready, load]) = document_timing {
                                result_trace.log(format_args!(
                                    "document_timing_ms response_start={response_start:.1} response_end={response_end:.1} dom_interactive={interactive:.1} dom_ready={dom_ready:.1} load={load:.1}"
                                ));
                            }
                            Ok(capture)
                        },
                        Some(PageResult::NeedsSignIn {
                            needs_sign_in: true,
                        }) => Err(ComcPageError::NeedsSignIn),
                        Some(PageResult::Failed { error }) => {
                            Err(ComcPageError::Unavailable(error))
                        }
                        Some(PageResult::InventoryError { messages }) => {
                            Err(ComcPageError::Unavailable(
                                messages
                                    .last()
                                    .cloned()
                                    .unwrap_or_else(|| "COMC inventory refresh failed.".into()),
                            ))
                        }
                        _ => Err(ComcPageError::unavailable(
                            "Could not read the completed COMC page.",
                        )),
                    };
                    result_trace.log(format_args!("parser_finished success={}", reply.is_ok()));
                    let _ = send.try_send(PageEvent::Complete(reply));
                };
                match kind {
                    CaptureKind::Watch { page, .. } => {
                        let result = comc_script(&format!(
                            "readRecentlyAddedWatch(document, location, {page})"
                        ));
                        webview.evaluate_javascript(
                            result.as_deref().unwrap_or("null"),
                            Some(COMC_SCRIPT_WORLD),
                            None,
                            None::<&webkit2gtk::gio::Cancellable>,
                            handle_result,
                        );
                    }
                    CaptureKind::Inventory { include_catalogue_links } => {
                        let (parser, _) = INVENTORY_PARSER
                            .rsplit_once("\nexport ")
                            .unwrap_or_default();
                        let script = format!(
                            "{parser}\n\
                             if (document.readyState === 'loading') {{\n\
                               await new Promise(resolve => document.addEventListener(\n\
                                 'DOMContentLoaded', resolve, {{ once: true }}));\n\
                             }}\n\
                             return await collectComcInventory(document, false, {include_catalogue_links});"
                        );
                        webview.call_async_javascript_function(
                            &scan_trace.reader_script(script),
                            None,
                            Some(COMC_SCRIPT_WORLD),
                            None,
                            None::<&webkit2gtk::gio::Cancellable>,
                            handle_result,
                        );
                    }
                    CaptureKind::RecentSales => {
                        webview.call_async_javascript_function(
                            &scan_trace.reader_script(recent_sales_script(
                                expected_url.as_str(), sales_checkpoint.as_ref()
                            )),
                            None,
                            Some(COMC_SCRIPT_WORLD),
                            None,
                            None::<&webkit2gtk::gio::Cancellable>,
                            handle_result,
                        );
                    }
                    CaptureKind::MarketSync(page) => {
                        let script = comc_script(&format!(
                            "readRecentlyAddedSync(document, location, {page})"
                        ));
                        webview.evaluate_javascript(
                            &scan_trace.document_script(script.as_deref().unwrap_or("null")),
                            Some(COMC_SCRIPT_WORLD), None,
                            None::<&webkit2gtk::gio::Cancellable>, handle_result,
                        );
                    }
                    CaptureKind::OwnedCard => {
                        let script = comc_script(r#"(() => {
                            if (!isComcSignedIn(document, location)) return {needsSignIn: true};
                            const canonical = document.querySelector('link[rel="canonical"]')?.href;
                            const url = location.pathname.startsWith('/Cards/') ? location.href : canonical;
                            const parsed = url ? new URL(url, location.href) : null;
                            return {capture: {ownedCardUrl: parsed?.origin === location.origin
                                ? parsed.origin + parsed.pathname : null}};
                        })()"#);
                        webview.evaluate_javascript(
                            script.as_deref().unwrap_or("null"), Some(COMC_SCRIPT_WORLD), None,
                            None::<&webkit2gtk::gio::Cancellable>, handle_result,
                        );
                    }
                    CaptureKind::Catalog => {
                        webview.call_async_javascript_function(
                            &catalog_script(),
                            None,
                            Some(COMC_SCRIPT_WORLD),
                            None,
                            None::<&webkit2gtk::gio::Cancellable>,
                            handle_result,
                        );
                    }
                }
            })
            .is_err()
        {
            let _ = on_dispatch_error.try_send(PageEvent::Complete(Err(ComcPageError::unavailable(
                "The COMC browser is unavailable.",
            ))));
        }
    }
}
