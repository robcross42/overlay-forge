//! Native COMC session windows. The WebKit profile is shared by these two windows.
use super::{WindowKind, WindowManager};
use hockey_comc_inventory::market::MarketView;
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
    AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use webkit2gtk::WebViewExt;

const COMC_HOME: &str = "https://www.comc.com/";
const WATCH_URL: &str = "https://www.comc.com/Cards/Hockey,sr,_RC_SN";
const MARKET_PARSER: &str = include_str!("../../../modules/hockey-cards/src/comcMarketParser.mjs");
const PAGE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum ComcPageError {
    NeedsSignIn,
    Unavailable(String),
}

impl ComcPageError {
    fn unavailable(message: &str) -> Self {
        Self::Unavailable(message.into())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", untagged)]
enum PageResult {
    Capture {
        capture: MarketView,
    },
    NeedsSignIn {
        #[serde(rename = "needsSignIn")]
        needs_sign_in: bool,
    },
    Failed {
        error: String,
    },
}

type PageReply = Result<MarketView, ComcPageError>;

#[derive(Clone, Default)]
struct PendingPage(Arc<Mutex<Option<PageRequest>>>);

struct PageRequest {
    url: Url,
    number: u8,
    send: mpsc::SyncSender<PageReply>,
}

pub struct ComcWatchBrowser {
    window: WebviewWindow,
    pending: PendingPage,
}

impl WindowManager {
    pub fn show_comc(&self, app: &AppHandle) -> Result<(), String> {
        let kind = WindowKind::ComcSignIn;
        if app.get_webview_window(kind.label()).is_some() {
            return self.show(app, kind);
        }
        let url = Url::parse(COMC_HOME).map_err(|_| "COMC sign-in is unavailable.")?;
        comc_builder(app, kind, url)?
            .visible(true)
            .focused(true)
            .on_navigation(allowed_sign_in)
            .build()
            .map_err(|_| "Could not open the COMC sign-in window.")?;
        Ok(())
    }

    pub fn close_comc_sign_in(&self, app: &AppHandle) -> Result<(), String> {
        if let Some(window) = app.get_webview_window(WindowKind::ComcSignIn.label()) {
            window
                .destroy()
                .map_err(|_| "Could not close the COMC sign-in window.")?;
        }
        Ok(())
    }

    pub fn open_comc_watch(&self, app: &AppHandle) -> Result<ComcWatchBrowser, String> {
        let kind = WindowKind::ComcWatch;
        if app.get_webview_window(kind.label()).is_some() {
            return Err("A COMC scan window is already open.".into());
        }
        let blank = Url::parse("about:blank").map_err(|_| "COMC scan window is unavailable.")?;
        let pending = PendingPage::default();
        let navigation = pending.clone();
        let finished = pending.clone();
        let window = comc_builder(app, kind, blank)?
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .on_navigation(move |url| navigation.allow(url))
            .on_page_load(move |window, load| {
                if load.event() == PageLoadEvent::Finished {
                    finished.capture(window, load.url());
                }
            })
            .build()
            .map_err(|_| "Could not open the COMC background window.")?;
        Ok(ComcWatchBrowser { window, pending })
    }
}

fn comc_builder(
    app: &AppHandle,
    kind: WindowKind,
    url: Url,
) -> Result<WebviewWindowBuilder<'_, tauri::Wry, AppHandle>, String> {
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

fn sign_in_host(url: &Url) -> bool {
    allowed_sign_in(url) && url.host_str() == Some("signin.comc.com")
}

impl ComcWatchBrowser {
    /// Must be called on the watch worker. WebKit callbacks run on the UI thread.
    pub fn read_page(&self, number: u8) -> PageReply {
        if !(1..=10).contains(&number) {
            return Err(ComcPageError::unavailable("Invalid COMC watch page."));
        }
        let destination = if number == 1 {
            WATCH_URL.to_owned()
        } else {
            format!("{WATCH_URL},p{number}")
        };
        let url = Url::parse(&destination)
            .map_err(|_| ComcPageError::unavailable("Invalid COMC watch page."))?;
        let (send, receive) = mpsc::sync_channel(1);
        {
            let mut pending = self
                .pending
                .0
                .lock()
                .map_err(|_| ComcPageError::unavailable("The COMC browser is unavailable."))?;
            if pending.is_some() {
                return Err(ComcPageError::unavailable("The COMC browser is busy."));
            }
            *pending = Some(PageRequest {
                url: url.clone(),
                number,
                send,
            });
        }
        let result = self
            .window
            .navigate(url)
            .map_err(|_| ComcPageError::unavailable("Could not navigate to the COMC watch page."))
            .and_then(|()| {
                receive.recv_timeout(PAGE_TIMEOUT).map_err(|_| {
                    ComcPageError::unavailable("COMC did not finish loading the watch page.")
                })
            });
        if let Ok(mut pending) = self.pending.0.lock() {
            pending.take();
        }
        result?
    }
}

impl Drop for ComcWatchBrowser {
    fn drop(&mut self) {
        let _ = self.window.destroy();
    }
}

impl PendingPage {
    fn allow(&self, url: &Url) -> bool {
        if url.as_str() == "about:blank" || sign_in_host(url) {
            return true;
        }
        // WebKit's navigation policy can also see frame navigations. Reject unfamiliar
        // URLs here and classify failures using the completed top-level load only.
        self.0
            .lock()
            .ok()
            .is_some_and(|pending| pending.as_ref().is_some_and(|request| &request.url == url))
    }

    fn capture(&self, window: WebviewWindow, url: &Url) {
        let Ok(mut pending) = self.0.lock() else {
            return;
        };
        if sign_in_host(url) {
            if let Some(request) = pending.take() {
                let _ = request.send.try_send(Err(ComcPageError::NeedsSignIn));
            }
            return;
        }
        if !pending.as_ref().is_some_and(|request| &request.url == url) {
            return;
        }
        let Some(request) = pending.take() else {
            return;
        };
        drop(pending);
        let send = request.send.clone();
        if window.with_webview(move |webview| {
            let webview = webview.inner();
            if webview.uri().as_deref() != Some(request.url.as_str()) {
                let _ = send.try_send(Err(ComcPageError::unavailable("COMC changed the active watch page.")));
                return;
            }
            let Some((parser, _exports)) = MARKET_PARSER.rsplit_once("\nexport ") else {
                let _ = send.try_send(Err(ComcPageError::unavailable("The COMC listing parser is unavailable.")));
                return;
            };
            let script = format!("(() => {{ {parser}\nreturn readRecentlyAddedWatch(document, location, {}); }})()", request.number);
            webview.evaluate_javascript(
                &script,
                Some("overlay-forge-comc-watch"),
                None,
                None::<&webkit2gtk::gio::Cancellable>,
                move |result| {
                    let response = result.ok()
                        .and_then(|value| value.to_json(0))
                        .filter(|json| json.len() <= 1024 * 1024)
                        .and_then(|json| serde_json::from_str::<PageResult>(&json).ok());
                    let reply = match response {
                        Some(PageResult::Capture { capture }) => Ok(capture),
                        Some(PageResult::NeedsSignIn { needs_sign_in: true }) => Err(ComcPageError::NeedsSignIn),
                        Some(PageResult::Failed { error }) => Err(ComcPageError::Unavailable(error)),
                        _ => Err(ComcPageError::unavailable("Could not read the completed COMC watch page.")),
                    };
                    let _ = send.try_send(reply);
                },
            );
        }).is_err() {
            let _ = request.send.try_send(Err(ComcPageError::unavailable("The COMC browser is unavailable.")));
        }
    }
}
