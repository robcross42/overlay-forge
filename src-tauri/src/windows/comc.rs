//! Native COMC session windows. The WebKit profile is shared by these two windows.
use super::{
    comc_trace::{self, ScanStepTrace},
    WindowKind, WindowManager,
};
use crate::{comc_credentials::ComcCredentials, comc_pacing::Pacing, profiles::ProfileService};
use hockey_comc_inventory::{
    activity::{ActivityReason, SalesActivity},
    catalog_index::CatalogPage, import::InventoryCapture, market::{AuctionListing, MarketView, valid_auction_url},
    sync::MarketFilter,
    sales::{LatestSale, PriceDeferralReason, SaleRow, SalesReadCheckpoint},
};
use javascriptcore::ValueExt;
use serde::Deserialize;
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent},
    AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use webkit2gtk::{
    glib, HardwareAccelerationPolicy, NetworkError, SettingsExt, URIResponseExt, WebResourceExt,
    WebViewExt, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes,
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
const SIGN_IN_CLOSED_EVENT: &str = "hockey-watch-comc-sign-in-closed";
const PAGE_TIMEOUT: Duration = Duration::from_secs(30);
const SYNC_RECENT_SALES_PAGES: u16 = 1;
const VERIFICATION_TIMEOUT: Duration = Duration::from_secs(300);
const RECENT_SALES_VERIFICATION_TIMEOUT: Duration = Duration::from_secs(60);
const CARD_PAGE_TIMEOUT: &str = "The COMC card page did not respond in time.";
const RECENT_SALES_TIMEOUT: &str = "The COMC card opened, but reading Recent Sales timed out.";
const WATCH_VERIFICATION_EVENT: &str = "hockey-watch-comc-verification";
const SIGN_IN_ACCESS_EVENT: &str = "hockey-watch-comc-sign-in-access";
const SIGN_IN_VERIFICATION_TIMEOUT: Duration = Duration::from_secs(120);
const SIGN_IN_PROGRESS_TIMEOUT: Duration = Duration::from_secs(60);
// A browser-local iframe document used by the provider's challenge. Permit
// the exact URI during a confirmed challenge in the current COMC window.
const VERIFICATION_FRAME: &str = "about:srcdoc";
const RECOVERY_ACTION: &str = "Use Reset COMC session if the problem persists.";

#[derive(Clone, Copy, Deserialize)]
struct ComcResponse {
    status: u32,
    challenge: bool,
    #[serde(default, rename = "retryAfter", deserialize_with = "retry_after_header")]
    retry_after_ms: u64,
}

fn retry_after_header<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    let header = Option::<String>::deserialize(deserializer)?;
    Ok(header
        .as_deref()
        .filter(|value| value.len() <= 256)
        .map_or(0, comc_trace::retry_after_ms))
}

impl ComcResponse {
    fn main_document(view: &webkit2gtk::WebView) -> Option<Self> {
        let response = view.main_resource()?.response()?;
        let headers = response.http_headers();
        let challenge = headers
            .as_ref()
            .and_then(|headers| headers.one("cf-mitigated"))
            .is_some_and(|value| value.eq_ignore_ascii_case("challenge"));
        let retry_after_ms = headers
            .as_ref()
            .and_then(|headers| headers.one("retry-after"))
            .map_or(0, |value| comc_trace::retry_after_ms(value.as_str()));
        Some(Self {
            status: response.status_code(),
            challenge,
            retry_after_ms,
        })
    }

    fn log(self, phase: &str, outcome: &str, elapsed: Duration) {
        eprintln!(
            "comc-access phase={phase} status={} challenge={} outcome={outcome} elapsed_ms={}",
            self.status, self.challenge, elapsed.as_millis()
        );
    }

    fn blocked(self, operation: &str) -> ComcPageError {
        let provider = if self.challenge { " with Cloudflare verification" } else { "" };
        let message = format!("{operation} returned HTTP {}{provider}.", self.status);
        if self.challenge || matches!(self.status, 401 | 403) {
            ComcPageError::ActionRequired(format!(
                "{message} Open Connect COMC before retrying. {RECOVERY_ACTION}"
            ))
        } else {
            match self.status {
                408 | 429 | 500..=599 => ComcPageError::transient(message, self.retry_after_ms),
                404 | 410 => ComcPageError::Unavailable(format!(
                    "{message} The requested COMC page is unavailable."
                )),
                _ => ComcPageError::Unavailable(message),
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Challenge {
    response: ComcResponse,
    started: Instant,
    timed_out: bool,
}

impl Challenge {
    fn start(response: ComcResponse, phase: &str) -> Self {
        response.log(phase, "verification-required", Duration::ZERO);
        Self { response, started: Instant::now(), timed_out: false }
    }

    fn log(self, phase: &str, outcome: &str) {
        self.response.log(phase, outcome, self.started.elapsed());
    }

    fn incomplete(self) -> ComcPageError {
        ComcPageError::ActionRequired(format!(
            "COMC verification (HTTP {}) did not complete. Connect to COMC and try again.",
            self.response.status
        ))
    }
}

#[derive(Debug)]
pub enum RecentSalesTimeout {
    InitialPage,
    ReadingSales,
}

#[derive(Debug)]
pub enum ComcPageError {
    NeedsSignIn,
    NeedsBrowserVerification(String),
    ActionRequired(String),
    Unavailable(String),
    MissingCard { status: u32, retry_after_ms: u64 },
    Transient {
        message: String,
        retry_after_ms: u64,
        timeout: Option<RecentSalesTimeout>,
    },
}

impl ComcPageError {
    fn unavailable(message: &str) -> Self {
        Self::Unavailable(message.into())
    }

    fn transient(message: String, retry_after_ms: u64) -> Self {
        Self::Transient { message, retry_after_ms, timeout: None }
    }

    fn interrupted() -> Self {
        Self::ActionRequired("The COMC browser stopped during the scan. Reconnect and try again.".into())
    }

    pub fn is_recent_sales_timeout(&self) -> bool {
        matches!(self, Self::Transient { timeout: Some(_), .. })
    }

    pub fn is_initial_card_timeout(&self) -> bool {
        matches!(self, Self::Transient { timeout: Some(RecentSalesTimeout::InitialPage), .. })
    }

    pub fn into_message(self, sign_in_message: &str) -> String {
        match self {
            Self::NeedsSignIn => sign_in_message.into(),
            Self::MissingCard { status, .. } => format!("COMC card page returned HTTP {status}."),
            Self::NeedsBrowserVerification(message)
            | Self::ActionRequired(message)
            | Self::Unavailable(message)
            | Self::Transient { message, .. } => message,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", untagged)]
enum PageResult {
    Capture {
        capture: Capture,
        #[serde(default, rename = "documentTiming")]
        document_timing: Option<[f64; 5]>,
        #[serde(default, rename = "fetchTiming")]
        fetch_timing: Option<[f64; 2]>,
    },
    HttpError {
        access: ComcResponse,
        step: String,
    },
    ReaderTimeout {
        #[serde(rename = "readerTimeout")]
        reader_timeout: bool,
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
enum ReaderResult {
    Traced {
        result: PageResult,
        #[serde(rename = "rateLimitRetryAfterMs")]
        rate_limit_retry_after_ms: Option<u64>,
    },
    Original(PageResult),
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
    pub listings: Option<hockey_comc_inventory::watchlist::Listings>,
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
    #[serde(default, rename = "latestSale")]
    pub latest_sale: Option<LatestSale>,
    #[serde(default, rename = "priceDeferralReason")]
    pub price_deferral_reason: Option<PriceDeferralReason>,
    #[serde(default, rename = "salesActivity")]
    pub sales_activity: Option<SalesActivity>,
    #[serde(default, rename = "activityDeferralReason")]
    pub activity_deferral_reason: Option<ActivityReason>,
}

#[derive(Deserialize)]
pub struct MarketSyncPage {
    pub market: Option<MarketView>,
    #[serde(default)]
    pub auctions: Vec<AuctionListing>,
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
    MarketSync(u16, MarketFilter),
    ScopedMarket(u16),
    OwnedCard,
    AuctionCard,
}

type PageReply = Result<Capture, ComcPageError>;

enum PageEvent {
    Complete(PageReply),
    Verification(ComcResponse),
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
    challenge: Option<Challenge>,
    started: Option<Instant>,
    fill_failed: bool,
    access_error: Option<String>,
}

pub(crate) struct ComcSignInProgress {
    pub active: bool,
    pub connecting: bool,
    pub message: Option<String>,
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
    challenge: Option<Challenge>,
    started: Instant,
    identity: Arc<()>,
    scan_trace: ScanStepTrace,
    send: mpsc::SyncSender<PageEvent>,
}

pub struct ComcWatchBrowser {
    window: WebviewWindow,
    pending: PendingPage,
    scan_trace: ScanStepTrace,
    generation: u64,
}

impl CaptureKind {
    fn phase(self) -> &'static str {
        match self {
            Self::Watch { .. } => "watch",
            Self::Inventory { .. } => "inventory",
            Self::RecentSales => "recent-sales-card",
            Self::Catalog => "catalogue",
            Self::MarketSync(..) | Self::ScopedMarket(_) => "recently-added",
            Self::OwnedCard => "owned-card-match",
            Self::AuctionCard => "auction-card-match",
        }
    }

    fn operation(self) -> &'static str {
        match self {
            Self::Watch { .. } => "COMC watch page",
            Self::Inventory { .. } => "COMC Inventory Manager",
            Self::RecentSales => "COMC card page (initial GET)",
            Self::Catalog => "COMC catalogue page (initial GET)",
            Self::MarketSync(..) | Self::ScopedMarket(_) => "COMC Recently Added page",
            Self::OwnedCard => "COMC owned card page",
            Self::AuctionCard => "COMC auction listing page",
        }
    }

    fn interactive(self) -> bool {
        !matches!(self, Self::Watch { manual: false, .. })
    }

    fn timeout(self, reading: bool) -> ComcPageError {
        let (message, timeout) = match self {
            Self::Inventory { .. } if reading => (
                "COMC Inventory Manager opened, but the inventory read timed out. Try refreshing again.", None),
            Self::Inventory { .. } => (
                "COMC Inventory Manager did not respond in time. Try reconnecting to COMC.", None),
            Self::RecentSales if reading => (RECENT_SALES_TIMEOUT, Some(RecentSalesTimeout::ReadingSales)),
            Self::RecentSales => (CARD_PAGE_TIMEOUT, Some(RecentSalesTimeout::InitialPage)),
            Self::Watch { .. } => ("COMC did not finish loading. Check your connection and try again.", None),
            Self::Catalog => ("COMC catalogue did not finish loading. Check your connection and try again.", None),
            Self::MarketSync(..) | Self::ScopedMarket(_) => ("COMC Recently Added did not finish loading.", None),
            Self::OwnedCard => ("The owned COMC item did not finish loading.", None),
            Self::AuctionCard => ("The COMC auction listing did not finish loading.", None),
        };
        ComcPageError::Transient { message: message.into(), retry_after_ms: 0, timeout }
    }
}

impl WindowManager {
    pub(crate) fn comc_sign_in_progress(&self) -> Result<ComcSignInProgress, String> {
        self.comc_sign_in.progress()
    }

    pub(crate) fn show_comc(
        &self,
        app: &AppHandle,
        credentials: Option<(String, ComcCredentials)>,
        check_existing: bool,
        automatic: bool,
    ) -> Result<(), String> {
        let _session = self.comc_session.try_lock().map_err(|_| "The COMC browser is busy.")?;
        if automatic && self.comc_sign_in.active()? {
            return Ok(());
        }
        self.show_comc_session(app, credentials, check_existing)
    }

    fn show_comc_session(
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
            let navigation_login = login.clone();
            let window = comc_builder(app, kind)?
                .visible(true)
                .focused(focus_for_manual_sign_in)
                .on_navigation(move |url| {
                    navigation_trace.navigation(
                        url,
                        url.as_str() == "about:blank"
                            || allowed_sign_in(url)
                            || comc_verification(url)
                            || (url.as_str() == VERIFICATION_FRAME && navigation_login.verifying()),
                    )
                })
                .on_page_load(move |window, load| {
                    if load.event() == PageLoadEvent::Started && allowed_sign_in(load.url()) {
                        login.observe(window, load.url().clone());
                    } else if load.event() == PageLoadEvent::Finished {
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
        sign_in_access(&window, "");
        navigate_comc_view(&window, destination, true).map_err(|_| {
            self.comc_sign_in.reset();
            "Could not open the COMC sign-in page.".into()
        })
    }

    pub fn close_comc_sign_in(&self, app: &AppHandle) -> Result<(), String> {
        self.comc_sign_in.reset();
        let _ = app.emit_to(WindowKind::Main.label(), SIGN_IN_ACCESS_EVENT, "");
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
        let session = self.comc_session.try_lock().map_err(|_| "The COMC browser is busy.")?;
        self.open_comc_watch_session(app, *session)
    }

    fn open_comc_watch_session(
        &self,
        app: &AppHandle,
        generation: u64,
    ) -> Result<ComcWatchBrowser, String> {
        let kind = WindowKind::ComcWatch;
        let pending = self.comc_watch_pending.clone();
        if let Some(window) = app.get_webview_window(kind.label()) {
            return Ok(ComcWatchBrowser {
                window,
                pending,
                generation,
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
                // Resource-level rate limiting must be observed even when detailed tracing is off.
                monitor.trace.attach_scan(&page, COMC_SCRIPT_WORLD);
                let crashed = monitor.clone();
                page.connect_web_process_terminated(move |_, _| {
                    crashed.interrupt();
                });
                page.connect_load_failed(move |_, _, uri, error| {
                    if !error.matches(NetworkError::Cancelled) {
                        monitor.load_failed(uri, error.matches(webkit2gtk::gio::IOErrorEnum::TimedOut));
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
            generation,
            scan_trace: ScanStepTrace::default(),
        })
    }

    pub(crate) fn reset_comc(
        &self,
        app: &AppHandle,
        credentials: Option<(String, ComcCredentials)>,
    ) -> Result<(), String> {
        let mut session = self.comc_session.try_lock().map_err(|_| "The COMC browser is busy.")?;
        if self.comc_watch_pending.request.lock().map_err(|_| "The COMC browser is unavailable.")?.is_some() {
            return Err("Stop the scan and wait for its current step to finish before resetting COMC.".into());
        }
        let started = Instant::now();
        let result = self.clear_comc_profile(app, &mut session).and_then(|()| {
            crate::hockey_watch::reset_connection(app);
            self.show_comc_session(app, credentials, false)
        });
        let outcome = if result.is_ok() { "opened-fresh-sign-in" } else { "failed" };
        eprintln!("comc-access phase=session-reset outcome={outcome} elapsed_ms={}", started.elapsed().as_millis());
        result
    }

    fn clear_comc_profile(&self, app: &AppHandle, session: &mut u64) -> Result<(), String> {
        let directory = private_profile(app)?;
        let browser = self.open_comc_watch_session(app, *session)?;
        let sign_in = app.get_webview_window(WindowKind::ComcSignIn.label());
        self.comc_sign_in.reset();
        *session += 1;
        let (send, receive) = mpsc::sync_channel(1);
        let watch = browser.window;
        watch.clone().with_webview(move |view| {
            let page = view.inner();
            let manager = page.website_data_manager().filter(|manager| {
                manager.base_data_directory().as_deref().map(std::path::Path::new) == Some(directory.as_path())
            });
            let Some(manager) = manager else {
                let _ = send.send(Err("Could not verify the private COMC browser profile."));
                return;
            };

            // Both windows share the context keyed by this private data directory.
            // Request destruction before clearing so no live COMC page can write back into it.
            if let Some(sign_in) = sign_in {
                if sign_in.destroy().is_err() {
                    let _ = send.send(Err("Could not close the COMC sign-in window."));
                    return;
                }
            }
            if watch.destroy().is_err() {
                let _ = send.send(Err("Could not close the COMC scan window."));
                return;
            }
            glib::idle_add_local_once(move || {
                let cancel = webkit2gtk::gio::Cancellable::new();
                let interrupt = cancel.clone();
                let timer = glib::timeout_add_local_once(Duration::from_secs(20), move || {
                    use webkit2gtk::gio::prelude::CancellableExt;
                    interrupt.cancel();
                });
                let finished = cancel.clone();
                manager.clear(WebsiteDataTypes::ALL, glib::TimeSpan::from_microseconds(0), Some(&cancel), move |result| {
                    use webkit2gtk::gio::prelude::CancellableExt;
                    if !finished.is_cancelled() {
                        timer.remove();
                    }
                    let _ = send.send(result.map_err(|_| "Could not clear the private COMC browser session."));
                });
            });
        }).map_err(|_| "Could not access the private COMC browser profile.")?;
        receive.recv().map_err(|_| "The COMC session reset was interrupted.")??;
        Ok(())
    }

    fn show_comc_verification(&self, app: &AppHandle, response: ComcResponse) -> Result<(), String> {
        self.show(app, WindowKind::ComcWatch)?;
        let _ = app.emit_to(WindowKind::Main.label(), WATCH_VERIFICATION_EVENT, Some(response.status));
        Ok(())
    }

    fn close_comc_verification(&self, app: &AppHandle) {
        if let Some(window) = app.get_webview_window(WindowKind::ComcWatch.label()) {
            let _ = window.with_webview(|view| view.inner().stop_loading());
        }
        if self.hide(app, WindowKind::ComcWatch).is_ok() {
            let _ = self.show(app, WindowKind::Main);
        }
        let _ = app.emit_to(WindowKind::Main.label(), WATCH_VERIFICATION_EVENT, None::<u32>);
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
    fn active(&self) -> Result<bool, String> {
        self.attempt.lock()
            .map(|attempt| attempt.phase != SignInPhase::Idle)
            .map_err(|_| "The COMC sign-in is busy.".into())
    }

    fn progress(&self) -> Result<ComcSignInProgress, String> {
        let attempt = self.attempt.lock().map_err(|_| "The COMC sign-in is busy.")?;
        let active = attempt.phase != SignInPhase::Idle;
        let (connecting, message) = if !active {
            (false, None)
        } else if attempt.challenge.is_some() {
            (true, Some("Complete COMC verification in the Ubuntu desktop sign-in window.".into()))
        } else if let Some(error) = &attempt.access_error {
            (false, Some(error.clone()))
        } else if attempt.fill_failed {
            (false, Some("The COMC login form could not be submitted. Retry the connection or review the Ubuntu sign-in window.".into()))
        } else if attempt.started.is_some_and(|started| started.elapsed() >= SIGN_IN_PROGRESS_TIMEOUT) {
            (false, Some("COMC sign-in has timed out. Retry the connection or review the Ubuntu sign-in window.".into()))
        } else {
            (true, None)
        };
        Ok(ComcSignInProgress { active, connecting, message })
    }

    fn verifying(&self) -> bool {
        self.attempt.lock().is_ok_and(|attempt| attempt.challenge.is_some())
    }

    fn begin(
        &self,
        phase: SignInPhase,
        credentials: Option<(String, ComcCredentials)>,
    ) -> Result<(), String> {
        let mut attempt = self.attempt.lock().map_err(|_| "The COMC sign-in is busy.")?;
        if let Some(challenge) = attempt.challenge.take() {
            challenge.log("sign-in", "replaced");
        }
        self.trace.end("replaced");
        if phase == SignInPhase::SigningIn {
            self.trace.begin();
        }
        attempt.revision += 1;
        attempt.phase = phase;
        attempt.credentials = credentials;
        attempt.started = Some(Instant::now());
        attempt.fill_failed = false;
        attempt.access_error = None;
        Ok(())
    }

    fn reset(&self) {
        if let Ok(mut attempt) = self.attempt.lock() {
            if let Some(challenge) = attempt.challenge.take() {
                challenge.log("sign-in", "closed-or-reset");
            }
            self.trace.end("closed or reset");
            attempt.revision += 1;
            attempt.phase = SignInPhase::Idle;
            attempt.credentials = None;
            attempt.started = None;
            attempt.fill_failed = false;
            attempt.access_error = None;
        }
    }

    fn observe(&self, window: WebviewWindow, url: Url) {
        let login = self.clone();
        let sign_in = window.clone();
        let _ = window.with_webview(move |view| {
            let view = view.inner();
            if view.uri().as_deref() == Some(url.as_str()) {
                if let Some(response) = ComcResponse::main_document(&view) {
                    login.observe_response(sign_in, response);
                }
            }
        });
    }

    fn observe_response(&self, window: WebviewWindow, response: ComcResponse) {
        let Ok(mut attempt) = self.attempt.lock() else { return };
        if attempt.phase == SignInPhase::Idle {
            return;
        }
        if response.challenge {
            if attempt.challenge.is_some() {
                return;
            }
            let challenge = Challenge::start(response, "sign-in");
            attempt.challenge = Some(challenge);
            let revision = attempt.revision;
            drop(attempt);
            sign_in_access(&window, &format!(
                "COMC sign-in returned HTTP {}. Complete Cloudflare verification in the COMC window.",
                response.status
            ));
            let login = self.clone();
            glib::timeout_add_local_once(SIGN_IN_VERIFICATION_TIMEOUT, move || {
                let Ok(mut attempt) = login.attempt.lock() else { return };
                if attempt.revision != revision {
                    return;
                }
                let Some(pending) = attempt.challenge.as_mut().filter(|pending| pending.started == challenge.started) else {
                    return;
                };
                pending.timed_out = true;
                pending.log("sign-in", "verification-timeout");
                drop(attempt);
                sign_in_access(&window, &format!(
                    "COMC sign-in verification is still waiting after {} seconds (HTTP {}). {RECOVERY_ACTION}",
                    SIGN_IN_VERIFICATION_TIMEOUT.as_secs(), response.status
                ));
            });
        } else {
            if let Some(challenge) = attempt.challenge.take() {
                let outcome = match (response.status, challenge.timed_out) {
                    (200..=399, false) => "verification-cleared",
                    (200..=399, true) => "verification-cleared-after-timeout",
                    _ => "verification-ended-with-http-error",
                };
                challenge.log("sign-in", outcome);
            }
            let message = if response.status >= 400 {
                response.log("sign-in", "http-error", Duration::ZERO);
                Some(format!("COMC sign-in returned HTTP {}. {RECOVERY_ACTION}", response.status))
            } else {
                None
            };
            attempt.access_error = message.clone();
            drop(attempt);
            sign_in_access(&window, message.as_deref().unwrap_or_default());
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
        check_sign_in(window, url, move |window, signed_in| {
            if signed_in {
                login.confirm(window, revision);
            } else {
                login.sign_in_if_needed(window, revision);
            }
        });
    }

    fn sign_in_if_needed(&self, window: &WebviewWindow, revision: u64) {
        let Ok(mut attempt) = self.attempt.lock() else { return };
        // Only the automatic check has credentials waiting in this phase.
        // Do not retry an already submitted or manually entered login.
        if attempt.revision != revision || attempt.phase != SignInPhase::Checking
            || attempt.credentials.is_none() || attempt.challenge.is_some() {
            return;
        }
        attempt.revision += 1;
        attempt.phase = SignInPhase::SigningIn;
        attempt.started = Some(Instant::now());
        drop(attempt);
        crate::hockey_watch::reset_connection(window.app_handle());
        self.trace.begin();
        if navigate_comc_view(window, COMC_LOGIN, true).is_err() {
            interrupt_sign_in(window);
        }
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
                attempt.started = Some(Instant::now());
                attempt.fill_failed = false;
                drop(attempt);
                self.trace.mark("sign-in accepted; checking session");
                if navigate_comc_view(window, COMC_HOME, true).is_err() {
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
        let Some(((session, credentials), revision)) = self.attempt.lock().ok().and_then(|mut pending| {
            let credentials = pending.credentials.take()?;
            // A session check may redirect straight to the identity provider.
            if pending.phase == SignInPhase::Checking {
                pending.revision += 1;
                pending.phase = SignInPhase::SigningIn;
                self.trace.begin();
            }
            pending.started = Some(Instant::now());
            Some((credentials, pending.revision))
        }) else {
            return;
        };
        let Ok(values) = serde_json::to_string(&credentials).map(Zeroizing::new) else {
            return;
        };
        let script = Zeroizing::new(format!(
            "if (location.origin !== 'https://signin.comc.com' ||
                location.pathname.toLowerCase() !== '{COMC_IDENTITY_PATH}') return false;
             const saved = {values};
             for (let attempt = 0; attempt < 120; attempt++) {{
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
        let login = self.clone();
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
                    let submitted = result.is_ok_and(|value| value.is_boolean() && value.to_boolean());
                    if let Ok(mut attempt) = login.attempt.lock() {
                        if attempt.revision != revision {
                            return;
                        }
                        attempt.fill_failed = !submitted;
                        attempt.started = Some(Instant::now());
                    }
                    let message = if submitted {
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

fn sign_in_access(window: &WebviewWindow, message: &str) {
    let _ = window.app_handle().emit_to(WindowKind::Main.label(), SIGN_IN_ACCESS_EVENT, message);
}

fn navigate_comc_view(window: &WebviewWindow, url: &str, load_images: bool) -> tauri::Result<()> {
    let uri = url.to_owned();
    window.with_webview(move |view| {
        let page = view.inner();
        if let Some(settings) = page.settings() {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
            settings.set_auto_load_images(load_images);
        }
        page.load_uri(&uri);
    })
}

fn check_sign_in(
    window: WebviewWindow,
    url: Url,
    checked: impl FnOnce(&WebviewWindow, bool) + Send + 'static,
) {
    // Leave unknown or blocked pages open for the owner. A positive sign-in
    // link is the same signed-out evidence used by the COMC page readers.
    let Some(script) = comc_script("isComcSignedIn(document, location) ? true :
        [...document.querySelectorAll('a, button')].some(link =>
            /^sign in(?:\\s*\\/\\s*sign up)?$/i.test(link.textContent?.trim() ?? '')) ||
        /\\bsign in\\b/i.test(document.getElementById('userButton')?.textContent ?? '') ? false : null") else {
        return;
    };
    let sign_in = window.clone();
    let _ = window.with_webview(move |view| {
        let page = view.inner();
        if page.uri().as_deref() != Some(url.as_str())
            || ComcResponse::main_document(&page).is_some_and(|response| response.challenge || response.status >= 400) {
            return;
        }
        let current_page = page.clone();
        page.evaluate_javascript(
            &script,
            Some(COMC_SCRIPT_WORLD),
            None,
            None::<&webkit2gtk::gio::Cancellable>,
            move |result| {
                if let Ok(value) = result {
                    if value.is_boolean() {
                        let signed_in = value.to_boolean();
                        glib::idle_add_local_once(move || {
                            if current_page.uri().as_deref() == Some(url.as_str()) {
                                checked(&sign_in, signed_in);
                            }
                        });
                    }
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
        } else {
            let _ = app.emit_to(WindowKind::Main.label(), SIGN_IN_CLOSED_EVENT, ());
        }
    }
}

fn comc_script(expression: &str) -> Option<String> {
    let (parser, _) = MARKET_PARSER.rsplit_once("\nexport ")?;
    Some(format!("(() => {{ {parser}\nreturn {expression}; }})()"))
}

#[derive(Clone, Copy)]
enum RecentSalesSource {
    Navigation,
    Fetch,
}

fn recent_sales_script(
    source: &str,
    checkpoint: Option<&SalesReadCheckpoint>,
    page_source: RecentSalesSource,
) -> String {
    let (inventory, _) = INVENTORY_PARSER
        .rsplit_once("\nexport ")
        .unwrap_or_default();
    let (_, reader) = RECENT_SALES_READER.split_once('\n').unwrap_or_default();
    let (reader, _) = reader.rsplit_once("\nexport ").unwrap_or_default();
    let source = serde_json::to_string(source).expect("serializing a string cannot fail");
    let (max_pages, pacing) = if checkpoint.is_some() {
        (SYNC_RECENT_SALES_PAGES.to_string(), Pacing::SalesCheck)
    } else {
        ("salesPageLimit".to_owned(), Pacing::Standard)
    };
    let watch_listings = checkpoint.is_some_and(|value| value.watch_listings);
    let checkpoint = serde_json::to_string(&checkpoint).expect("serializing a sales checkpoint cannot fail");
    let market = comc_script("({isComcSignedIn, cardOffers})").unwrap_or_default();
    let load_page = match page_source {
        RecentSalesSource::Navigation => r#"
            const salesPage = document;
            const salesUrl = new URL(location.href);
            if (document.readyState === 'loading') {
                await new Promise(resolve => document.addEventListener(
                    'DOMContentLoaded', resolve, { once: true }));
            }
        "#,
        RecentSalesSource::Fetch => r#"
            const salesUrl = new URL(sourceUrl);
            if (salesUrl.origin !== location.origin) {
                return {error: 'Open the signed-in COMC browser before fetching Recent Sales.'};
            }
            const started = performance.now();
            const response = await fetch(salesUrl.href, {
                credentials: 'same-origin',
                redirect: 'error',
                cache: 'no-store',
                signal: AbortSignal.timeout(30_000),
            });
            const headers = performance.now();
            if (!response.ok || response.headers.get('cf-mitigated')?.toLowerCase() === 'challenge') {
                throw new ComcHttpError(response, 'COMC card HTML GET');
            }
            const html = await response.text();
            fetchTiming = [headers - started, performance.now() - headers];
            const salesPage = parseComcHtml(html);
            if (!salesPage.querySelector('meta[itemprop="priceCurrency"]')) {
                return {error: 'COMC did not return a readable card page.'};
            }
        "#,
    };
    let pace_ms = pacing.delay_ms();
    format!(
        "const {{ComcHttpError, defaultComcPagePaceMs, parseComcHtml, visibleText}} = (() => {{
            {inventory}
            return {{ComcHttpError, defaultComcPagePaceMs, parseComcHtml, visibleText}};
        }})();
        {reader}
        const sourceUrl = {source};
        let fetchTiming = null;
        try {{
            {load_page}
            const market = {market};
            if (!market.isComcSignedIn(salesPage, salesUrl)) return {{needsSignIn: true}};
            const capture = await readAllRecentSales(salesPage, sourceUrl, {checkpoint}, {max_pages}, {pace_ms});
            if ({watch_listings}) capture.listings = market.cardOffers(salesPage, sourceUrl);
            return {{capture, fetchTiming}};
        }} catch (error) {{
            if (error instanceof ComcHttpError) {{
                return {{access: error.access, step: error.step}};
            }}
            if (error?.name === 'TimeoutError' || error?.name === 'AbortError'
                || error?.message?.toLowerCase().startsWith('fetch is aborted')) return {{readerTimeout: true}};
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
        self.read_sales(source, None, RecentSalesSource::Navigation)
    }

    pub fn refresh_recent_sales(
        &self,
        source: &str,
        checkpoint: SalesReadCheckpoint,
    ) -> Result<RecentSalesCapture, ComcPageError> {
        let mode = if self.window.url().ok().is_some_and(|url| comc_site(&url) && !sign_in_page(&url)) {
            RecentSalesSource::Fetch
        } else {
            self.scan_trace.log(format_args!("sales_origin_bootstrap"));
            RecentSalesSource::Navigation
        };
        if matches!(mode, RecentSalesSource::Navigation) {
            return self.read_sales(source, Some(checkpoint), mode);
        }

        let started = Instant::now();
        match self.read_sales(source, Some(checkpoint.clone()), mode) {
            Err(ComcPageError::NeedsBrowserVerification(_))
                if !ScanStepTrace::has_pending_rate_limit() =>
            {
                // Give COMC the normal visible browser verification flow, at the
                // same pacing used between steps. The capture remains pending.
                std::thread::sleep(Pacing::SalesCheck.after_step(started.elapsed()));
                if ScanStepTrace::has_pending_rate_limit() {
                    return Err(ComcPageError::NeedsBrowserVerification(
                        "Wait for COMC's rate-limit cooldown before verifying.".into(),
                    ));
                }
                self.scan_trace.log(format_args!("sales_fetch_verification_navigation"));
                self.read_sales(source, Some(checkpoint), RecentSalesSource::Navigation)
            }
            result => result,
        }
    }

    fn read_sales(
        &self,
        source: &str,
        checkpoint: Option<SalesReadCheckpoint>,
        mode: RecentSalesSource,
    ) -> Result<RecentSalesCapture, ComcPageError> {
        let timeout = match mode {
            RecentSalesSource::Navigation => Duration::from_secs(1230),
            RecentSalesSource::Fetch => Duration::from_secs(32),
        };
        match self.read_with_checkpoint(source, CaptureKind::RecentSales, timeout, checkpoint, mode)? {
            Capture::RecentSales(sales) => Ok(sales),
            _ => Err(ComcPageError::unavailable("Invalid COMC Recent Sales response.")),
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn probe_recent_sales(
        &self,
        source: &str,
        checkpoint: SalesReadCheckpoint,
        fetch: bool,
    ) -> Result<RecentSalesCapture, ComcPageError> {
        let mode = if fetch { RecentSalesSource::Fetch } else { RecentSalesSource::Navigation };
        self.read_sales(source, Some(checkpoint), mode)
    }

    pub fn read_catalog_page(&self, source: &str) -> Result<CatalogPage, ComcPageError> {
        match self.read(source, CaptureKind::Catalog, Duration::from_secs(60))? {
            Capture::Catalog(page) => Ok(page),
            _ => Err(ComcPageError::unavailable("Invalid COMC catalogue response.")),
        }
    }

    pub fn read_recently_added(&self, page: u16, filter: MarketFilter) -> Result<MarketSyncPage, ComcPageError> {
        let base = match filter {
            MarketFilter::BuyNow => "https://www.comc.com/Cards/Hockey,sr,vText,fb",
            MarketFilter::AllListings if page == 1 => "https://www.comc.com/Cards/Hockey,sr,vDetails",
            MarketFilter::AllListings => "https://www.comc.com/Cards/Hockey,sr,vText",
        };
        let url = if page == 1 { base.to_owned() } else { format!("{base},p{page}") };
        match self.read(&url, CaptureKind::MarketSync(page, filter), PAGE_TIMEOUT)? {
            Capture::MarketSync(result) => Ok(result),
            _ => Err(ComcPageError::unavailable("Invalid COMC Recently Added response.")),
        }
    }

    pub fn read_scoped_market(&self, path: &str, page: u16) -> Result<MarketSyncPage, ComcPageError> {
        if !path.starts_with("/Cards/Hockey/") || !(1..=100).contains(&page) {
            return Err(ComcPageError::unavailable("Invalid COMC search page."));
        }
        let Some(path_without_size) = path.strip_suffix(",i100") else {
            return Err(ComcPageError::unavailable("Invalid COMC search page size."));
        };
        let base = format!("https://www.comc.com{path_without_size}");
        let url = if page == 1 { format!("{base},i100") } else { format!("{base},p{page},i100") };
        match self.read(&url, CaptureKind::ScopedMarket(page), PAGE_TIMEOUT)? {
            // COMC can return HTTP 200 with a no-results message for a populated
            // search. Keep the pending page and prior completed results until
            // a retry returns listings; even an explicit empty message is ambiguous.
            Capture::MarketSync(result)
                if result.market.as_ref().map_or(true, |market| market.card_count() == 0)
                    && result.auctions.is_empty() =>
            {
                Err(ComcPageError::transient(
                    "COMC returned an empty search page. The results could not be verified.".into(),
                    7_500,
                ))
            }
            Capture::MarketSync(result) => Ok(result),
            _ => Err(ComcPageError::unavailable("Invalid COMC search response.")),
        }
    }

    pub fn resolve_auction_card(&self, url: &str) -> Result<Option<String>, ComcPageError> {
        if !valid_auction_url(url) {
            return Err(ComcPageError::unavailable("Invalid COMC auction listing URL."));
        }
        match self.read(url, CaptureKind::AuctionCard, PAGE_TIMEOUT)? {
            Capture::OwnedCard(result) => Ok(result.url),
            _ => Err(ComcPageError::unavailable("Invalid COMC auction card response.")),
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
        self.read_with_checkpoint(destination, kind, timeout, None, RecentSalesSource::Navigation)
    }

    fn read_with_checkpoint(
        &self,
        destination: &str,
        kind: CaptureKind,
        timeout: Duration,
        sales_checkpoint: Option<SalesReadCheckpoint>,
        page_source: RecentSalesSource,
    ) -> PageReply {
        let url = Url::parse(destination)
            .map_err(|_| ComcPageError::unavailable("Invalid COMC page."))?;
        let app = self.window.app_handle();
        let state = app.state::<crate::AppState>();
        let (send, receive) = mpsc::sync_channel(2);
        let fetch_reader = match page_source {
            RecentSalesSource::Navigation => None,
            RecentSalesSource::Fetch => Some((
                recent_sales_script(url.as_str(), sales_checkpoint.as_ref(), page_source),
                send.clone(),
            )),
        };
        {
            let session = state.windows.comc_session.try_lock()
                .map_err(|_| ComcPageError::unavailable("The COMC browser is busy."))?;
            if *session != self.generation {
                return Err(ComcPageError::ActionRequired("The COMC browser session was reset. Reopen the scan to continue.".into()));
            }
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
                evaluating: !matches!(page_source, RecentSalesSource::Navigation),
                challenge: None,
                started: Instant::now(),
                identity: Arc::new(()),
                scan_trace: self.scan_trace.clone(),
                send,
            });
        }
        let load = match page_source {
            RecentSalesSource::Navigation => {
                self.scan_trace.log(format_args!("navigation_requested"));
                navigate_comc_view(&self.window, url.as_str(), false)
                    .map_err(|_| ComcPageError::unavailable("Could not navigate to the COMC page."))
            }
            RecentSalesSource::Fetch => {
                self.scan_trace.log(format_args!("fetch_requested"));
                let trace = self.scan_trace.clone();
                let started = Instant::now();
                let (reader, send) = fetch_reader.expect("fetch reader prepared for a fetch");
                self.window.with_webview(move |view| {
                    let page = view.inner();
                    trace.log(format_args!("parser_started"));
                    page.call_async_javascript_function(
                        &trace.reader_script(reader),
                        None,
                        Some(COMC_SCRIPT_WORLD),
                        None,
                        None::<&webkit2gtk::gio::Cancellable>,
                        move |result| {
                            let reply = decode_page_result(result, 1024 * 1024, kind, started, &trace);
                            let _ = send.try_send(PageEvent::Complete(reply));
                        },
                    );
                }).map_err(|_| ComcPageError::unavailable("Could not open the COMC card reader."))
            }
        };
        let mut outcome = "verification-interrupted";
        let result = load.and_then(|()| {
                let load_timeout = timeout.min(PAGE_TIMEOUT);
                let verification_timeout = if matches!(kind, CaptureKind::RecentSales) {
                    RECENT_SALES_VERIFICATION_TIMEOUT
                } else {
                    VERIFICATION_TIMEOUT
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
                        match error {
                            mpsc::RecvTimeoutError::Timeout => self.pending.timeout(kind),
                            mpsc::RecvTimeoutError::Disconnected => ComcPageError::interrupted(),
                        }
                    })
                    .and_then(|event| match event {
                        PageEvent::Complete(reply) => reply,
                        PageEvent::Verification(response) => {
                            self.scan_trace.log(format_args!("verification_wait timeout_ms={}", verification_timeout.as_millis()));
                            match receive.recv_timeout(verification_timeout) {
                                Ok(PageEvent::Complete(reply)) => {
                                    if reply.is_ok() {
                                        outcome = "verification-cleared";
                                    }
                                    reply
                                }
                                _ => {
                                    outcome = "verification-timeout";
                                    self.scan_trace.log(format_args!("verification_timeout"));
                                    Err(ComcPageError::ActionRequired(format!(
                                        "Cloudflare verification for COMC (HTTP {}) timed out after {} seconds. Use Connect COMC and complete verification before retrying. {RECOVERY_ACTION}",
                                        response.status, verification_timeout.as_secs()
                                    )))
                                }
                            }
                        }
                    })
            });
        let challenge = self.pending.request.lock().ok().and_then(|pending| pending.as_ref()?.challenge);
        if let Some(challenge) = challenge {
            challenge.log(kind.phase(), outcome);
            state.windows.close_comc_verification(app);
        }
        if let Ok(mut pending) = self.pending.request.lock() {
            self.pending.trace.end_scan();
            pending.take();
        }
        match &result {
            Ok(Capture::Inventory(_) | Capture::RecentSales(_) | Capture::Catalog(_)) => {
                crate::hockey_watch::confirmed_sign_in(app);
            }
            Err(ComcPageError::NeedsSignIn) if matches!(page_source, RecentSalesSource::Navigation) => {
                crate::hockey_watch::reset_connection(app);
            }
            _ => {}
        }
        result
    }
}

fn decode_page_result(
    result: Result<javascriptcore::Value, glib::Error>,
    maximum: usize,
    kind: CaptureKind,
    started: Instant,
    trace: &ScanStepTrace,
) -> PageReply {
    let response = result
        .ok()
        .and_then(|value| value.to_json(0))
        .filter(|json| json.len() <= maximum)
        .and_then(|json| serde_json::from_str::<ReaderResult>(&json).ok());
    let response = response.map(|value| match value {
        ReaderResult::Traced { result, rate_limit_retry_after_ms } => {
            if let Some(delay) = rate_limit_retry_after_ms {
                trace.observe_rate_limit(delay, "reader");
            }
            result
        }
        ReaderResult::Original(result) => result,
    });
    let reply = match response {
        Some(PageResult::Capture { capture, document_timing, fetch_timing }) => {
            if let Some([headers, body]) = fetch_timing {
                trace.log(format_args!("fetch_timing_ms headers={headers:.1} body={body:.1}"));
            }
            if let Some([response_start, response_end, interactive, dom_ready, load]) = document_timing {
                trace.log(format_args!(
                    "document_timing_ms response_start={response_start:.1} response_end={response_end:.1} dom_interactive={interactive:.1} dom_ready={dom_ready:.1} load={load:.1}"
                ));
            }
            Ok(capture)
        },
        Some(PageResult::NeedsSignIn {
            needs_sign_in: true,
        }) => Err(ComcPageError::NeedsSignIn),
        Some(PageResult::HttpError { access, step }) => {
            let is_card_fetch = step == "COMC card HTML GET";
            let phase = match kind {
                CaptureKind::RecentSales if is_card_fetch => "recent-sales-card-fetch",
                CaptureKind::RecentSales => "recent-sales-pagination",
                CaptureKind::Inventory { .. } => "inventory-pagination",
                _ => kind.phase(),
            };
            access.log(phase, "http-error", started.elapsed());
            let failure = if is_card_fetch && !access.challenge && matches!(access.status, 404 | 410) {
                ComcPageError::MissingCard { status: access.status, retry_after_ms: access.retry_after_ms }
            } else if is_card_fetch && access.status == 403 && access.challenge {
                let message = "COMC card HTML GET returned HTTP 403 with Cloudflare verification.".into();
                if access.retry_after_ms > 0 {
                    ComcPageError::transient(message, access.retry_after_ms)
                } else {
                    ComcPageError::NeedsBrowserVerification(message)
                }
            } else {
                access.blocked(&step)
            };
            Err(failure)
        }
        Some(PageResult::ReaderTimeout { reader_timeout: true }) => {
            Err(kind.timeout(true))
        }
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
    trace.log(format_args!("parser_finished success={}", reply.is_ok()));
    reply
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
                    || (request.kind.interactive()
                        && (comc_verification(url)
                            || (request.challenge.is_some() && url.as_str() == VERIFICATION_FRAME)))
            })
        })
    }

    fn cancel_verification(&self) {
        if let Ok(pending) = self.request.lock() {
            if let Some(request) = pending.as_ref() {
                if let Some(challenge) = request.challenge {
                    let _ = request.send.try_send(PageEvent::Complete(Err(ComcPageError::ActionRequired(format!(
                        "COMC verification (HTTP {}) was closed. Connect to COMC and try again.",
                        challenge.response.status
                    )))));
                }
            }
        }
    }

    fn require_verification(
        &self,
        app: &AppHandle,
        identity: &Arc<()>,
        response: ComcResponse,
        webview: &webkit2gtk::WebView,
    ) {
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
        if request.challenge.is_some() {
            return;
        }
        let send = request.send.clone();
        if !request.kind.interactive() {
            request.evaluating = true;
            response.log(request.kind.phase(), "verification-required-background", request.started.elapsed());
            let _ = send.try_send(PageEvent::Complete(Err(response.blocked("COMC watch"))));
            return;
        }
        request.scan_trace.log(format_args!("verification_detected"));
        request.challenge = Some(Challenge::start(response, request.kind.phase()));
        drop(pending);

        if let Some(settings) = webview.settings() {
            settings.set_auto_load_images(true);
        }
        let event = match app.state::<crate::AppState>().windows.show_comc_verification(app, response) {
            Ok(()) => PageEvent::Verification(response),
            Err(message) => PageEvent::Complete(Err(ComcPageError::ActionRequired(format!(
                "COMC returned HTTP {} with Cloudflare verification. {message} {RECOVERY_ACTION}",
                response.status
            )))),
        };
        let _ = send.try_send(event);
    }

    fn interrupt(&self) {
        if let Ok(pending) = self.request.lock() {
            if let Some(request) = pending.as_ref() {
                let _ =
                    request
                        .send
                        .try_send(PageEvent::Complete(Err(ComcPageError::interrupted())));
            }
        }
    }

    fn load_failed(&self, uri: &str, timed_out: bool) {
        if let Ok(pending) = self.request.lock() {
            if let Some(request) = pending.as_ref() {
                if request.url.as_str() == uri {
                    let message = match request.kind {
                        CaptureKind::Inventory { .. } => "The COMC Inventory Manager page could not load. Try reconnecting to COMC.",
                        CaptureKind::RecentSales => "The COMC card page could not load. Check its URL and COMC sign-in.",
                        CaptureKind::Watch { .. } => "The COMC watch page could not load.",
                        CaptureKind::Catalog => "The COMC catalogue page could not load.",
                        CaptureKind::MarketSync(..) | CaptureKind::ScopedMarket(_) => "The COMC Recently Added page could not load.",
                        CaptureKind::OwnedCard => "The owned COMC item could not load.",
                        CaptureKind::AuctionCard => "The COMC auction listing could not load.",
                    };
                    let failure = if let Some(challenge) = request.challenge {
                        challenge.incomplete()
                    } else if timed_out {
                        request.kind.timeout(request.evaluating)
                    } else {
                        ComcPageError::unavailable(message)
                    };
                    let _ = request.send.try_send(PageEvent::Complete(Err(failure)));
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

    fn timeout(&self, kind: CaptureKind) -> ComcPageError {
        if let Ok(pending) = self.request.lock() {
            if let Some(request) = pending.as_ref() {
                if let Some(challenge) = request.challenge {
                    return challenge.incomplete();
                }
                return kind.timeout(request.evaluating);
            }
        }
        ComcPageError::interrupted()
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
            CaptureKind::Watch { .. } | CaptureKind::MarketSync(..) | CaptureKind::ScopedMarket(_)
                | CaptureKind::OwnedCard | CaptureKind::AuctionCard => PageLoadEvent::Finished,
        };
        let can_read = event == capture_event;
        if !(can_read || event == PageLoadEvent::Started) {
            return;
        }
        let sign_in_redirect = sign_in_page(url);
        if (&request.url != url && !sign_in_redirect
            && !(matches!(request.kind, CaptureKind::Catalog | CaptureKind::OwnedCard)
                && comc_site(url) && url.path().starts_with("/Cards/"))) || request.evaluating {
            return;
        }
        request.evaluating = can_read;
        let expected_url = url.clone();
        let requested_url = request.url.clone();
        let kind = request.kind;
        let scan_trace = request.scan_trace.clone();
        let started = request.started;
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
                if let Some(response) = ComcResponse::main_document(&webview) {
                    if response.status == 429 {
                        scan_trace.observe_rate_limit(response.retry_after_ms, "document");
                        response.log(kind.phase(), "http-error", started.elapsed());
                        let _ = send.try_send(PageEvent::Complete(Err(response.blocked(kind.operation()))));
                        return;
                    }
                    if response.challenge {
                        // Leave the WebView dispatcher before showing the window.
                        glib::idle_add_local_once(move || {
                            pending_page.require_verification(&app, &identity, response, &webview);
                        });
                        return;
                    }
                    if response.status >= 400 {
                        if event != PageLoadEvent::Started {
                            return;
                        }
                        if matches!(kind, CaptureKind::OwnedCard | CaptureKind::AuctionCard) && matches!(response.status, 404 | 410) {
                            let _ = send.try_send(PageEvent::Complete(Ok(Capture::OwnedCard(OwnedCard { url: None }))));
                            return;
                        }
                        response.log(kind.phase(), "http-error", started.elapsed());
                        let error = if matches!(kind, CaptureKind::RecentSales) && matches!(response.status, 404 | 410) {
                            ComcPageError::MissingCard { status: response.status, retry_after_ms: response.retry_after_ms }
                        } else {
                            response.blocked(kind.operation())
                        };
                        let _ = send.try_send(PageEvent::Complete(Err(error)));
                        return;
                    }
                }
                if sign_in_redirect {
                    let _ = send.try_send(PageEvent::Complete(Err(ComcPageError::NeedsSignIn)));
                    return;
                }
                if !can_read {
                    return;
                }
                let maximum = if matches!(kind, CaptureKind::Inventory { .. }) {
                    24 * 1024 * 1024
                } else {
                    1024 * 1024
                };
                scan_trace.log(format_args!("parser_started"));
                let result_trace = scan_trace.clone();
                let handle_result = move |result: Result<javascriptcore::Value, glib::Error>| {
                    let reply = decode_page_result(result, maximum, kind, started, &result_trace);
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
                        let pace_ms = Pacing::Standard.delay_ms();
                        let script = format!(
                            "{parser}\n\
                             if (document.readyState === 'loading') {{\n\
                               await new Promise(resolve => document.addEventListener(\n\
                                 'DOMContentLoaded', resolve, {{ once: true }}));\n\
                             }}\n\
                             return await collectComcInventory(document, false, {include_catalogue_links}, {pace_ms});"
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
                                expected_url.as_str(), sales_checkpoint.as_ref(), RecentSalesSource::Navigation,
                            )),
                            None,
                            Some(COMC_SCRIPT_WORLD),
                            None,
                            None::<&webkit2gtk::gio::Cancellable>,
                            handle_result,
                        );
                    }
                    CaptureKind::MarketSync(page, filter) => {
                        let script = comc_script(&format!(
                            "readRecentlyAddedSync(document, location, {page}, {})",
                            filter == MarketFilter::BuyNow
                        ));
                        webview.evaluate_javascript(
                            &scan_trace.document_script(script.as_deref().unwrap_or("null")),
                            Some(COMC_SCRIPT_WORLD), None,
                            None::<&webkit2gtk::gio::Cancellable>, handle_result,
                        );
                    }
                    CaptureKind::ScopedMarket(page) => {
                        let path = serde_json::to_string(requested_url.path()).unwrap_or_default();
                        let script = comc_script(&format!(
                            "readScopedRecentlyAdded(document, location, {path}, {page})"
                        ));
                        webview.evaluate_javascript(
                            &scan_trace.document_script(script.as_deref().unwrap_or("null")),
                            Some(COMC_SCRIPT_WORLD), None,
                            None::<&webkit2gtk::gio::Cancellable>, handle_result,
                        );
                    }
                    CaptureKind::AuctionCard => {
                        let script = comc_script("readAuctionCard(document, location)");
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
