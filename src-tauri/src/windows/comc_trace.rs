//! Opt-in, sanitized WebKit and step diagnostics for COMC.
use javascriptcore::ValueExt;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::Url;
use webkit2gtk::{
    gio, glib, glib::prelude::ObjectExt, LoadEvent, NetworkError, URIRequest, URIRequestExt,
    URIResponse, URIResponseExt, UserContentManagerExt, WebResource, WebResourceExt, WebView,
    WebViewExt,
};

static TRACE_USED: AtomicBool = AtomicBool::new(false);
const STALL_INTERVAL: Duration = Duration::from_secs(30);
const BODY_LIMIT: usize = 128 * 1024;
const SCAN_MESSAGE: &str = "overlayForgeComcScan";
const REQUEST_HEADERS: &[&str] = &[
    "content-type", "content-length", "sec-fetch-dest", "sec-fetch-mode", "sec-fetch-site",
];
const RESPONSE_HEADERS: &[&str] = &[
    "retry-after", "ratelimit", "ratelimit-policy", "ratelimit-limit",
    "ratelimit-remaining", "ratelimit-reset", "x-ratelimit-limit",
    "x-ratelimit-remaining", "x-ratelimit-reset", "x-ratelimit-retry-after",
    "date", "server", "cf-ray", "cf-mitigated", "cf-cache-status",
    "age", "cache-control", "expires", "last-modified",
    "content-type", "content-length", "content-encoding",
];
const READER_EVENT_LIMIT: usize = 8 * 1024;
static NEXT_STEP_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_SCAN_REQUEST_ID: AtomicU64 = AtomicU64::new(1);
// Resource responses can arrive after their card's reader has completed. The
// next sync step must still honor them. Zero means no observation; other values
// encode the maximum Retry-After in milliseconds plus one.
static PENDING_RATE_LIMIT: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Default)]
pub(crate) struct ScanStepTrace(Option<Arc<ScanStep>>);

struct ScanStep {
    run: String,
    id: u64,
    phase: &'static str,
    started: Instant,
    detailed: bool,
}

impl ScanStepTrace {
    pub(crate) fn begin(phase: &'static str, run: impl FnOnce() -> Option<String>) -> Self {
        let trace = Self(Some(Arc::new(ScanStep {
            run: run()
                .filter(|value| {
                    value.len() == 19
                        && value
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || matches!(byte, b' ' | b'-' | b':'))
                })
                .map_or_else(|| "unknown".into(), |value| value.replace(' ', "T")),
            id: NEXT_STEP_ID.fetch_add(1, Ordering::Relaxed),
            phase,
            started: Instant::now(),
            detailed: Self::enabled(),
        })));
        trace.log(format_args!("step_started"));
        trace
    }

    pub(super) fn enabled() -> bool {
        std::env::var_os("OVERLAY_FORGE_COMC_SCAN_TRACE").is_some_and(|value| value == "1")
    }

    fn detailed(&self) -> bool {
        self.0.as_ref().is_some_and(|step| step.detailed)
    }

    pub(super) fn has_pending_rate_limit() -> bool {
        PENDING_RATE_LIMIT.load(Ordering::Acquire) != 0
    }

    pub(crate) fn take_rate_limit_ms() -> Option<u64> {
        PENDING_RATE_LIMIT.swap(0, Ordering::AcqRel).checked_sub(1)
    }

    pub(crate) fn restore_rate_limit_ms(retry_after_ms: u64) {
        PENDING_RATE_LIMIT.fetch_max(retry_after_ms.saturating_add(1), Ordering::AcqRel);
    }

    pub(super) fn observe_rate_limit(&self, retry_after_ms: u64, source: &str) {
        if self.0.is_some() {
            Self::restore_rate_limit_ms(retry_after_ms);
            self.log_rate_limit(format_args!(
                "http_429 source={source} retry_after_ms={retry_after_ms}"
            ));
        }
    }

    pub(crate) fn log_rate_limit(&self, event: std::fmt::Arguments<'_>) {
        self.log_http_event("comc-rate-limit", event);
    }

    fn log_http_event(&self, prefix: &str, event: std::fmt::Arguments<'_>) {
        if let Some(step) = &self.0 {
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            eprintln!(
                "{prefix} ts_ms={timestamp} run={} step={} phase={} {event}",
                step.run, step.id, step.phase
            );
        }
    }

    pub(super) fn document_script(&self, script: &str) -> String {
        if !self.detailed() {
            return script.into();
        }
        format!(
            r#"(() => {{
                const result = {script};
                const nav = performance.getEntriesByType("navigation")[0];
                return nav && result ? {{
                    ...result,
                    documentTiming: [nav.responseStart, nav.responseEnd, nav.domInteractive,
                        nav.domContentLoadedEventEnd, nav.loadEventStart]
                }} : result;
            }})()"#
        )
    }

    pub(crate) fn log(&self, event: std::fmt::Arguments<'_>) {
        if let Some(step) = self.0.as_ref().filter(|step| step.detailed) {
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            eprintln!(
                "comc-scan ts_ms={timestamp} run={} step={} phase={} elapsed_ms={} {event}",
                step.run,
                step.id,
                step.phase,
                step.started.elapsed().as_millis()
            );
        }
    }

    pub(super) fn reader_script(&self, script: String) -> String {
        let Some(id) = self.id() else { return script };
        let detailed = self.detailed();
        let response_headers = serde_json::to_string(RESPONSE_HEADERS).unwrap_or_else(|_| "[]".into());
        format!(
            r#"let rateLimitRetryAfterMs = null;
            const fetch = (() => {{
                let sequence = 0;
                const log = (id, event, data) => {{
                    if (!{detailed}) return;
                    try {{
                        window.webkit.messageHandlers.{SCAN_MESSAGE}.postMessage({{
                            step: {id}, request: id, timestamp: Date.now(), detail: {{ event, ...data }}
                        }});
                    }} catch (_) {{ /* Diagnostics must not affect the reader. */ }}
                }};
                return async (input, options) => {{
                    const id = ++sequence;
                    const started = performance.now();
                    const method = options?.method === "POST" ? "POST" : "GET";
                    log(id, "request", {{ method }});
                    try {{
                        const response = await globalThis.fetch(input, options);
                        if (response.status === 429) {{
                            const target = new URL(response.url || input, location.href);
                            if (target.protocol === "https:" &&
                                (target.hostname === "comc.com" || target.hostname.endsWith(".comc.com"))) {{
                                const value = response.headers.get("Retry-After")?.trim() ?? "";
                                const ms = /^\d+$/.test(value) ? Number(value) * 1000 : Date.parse(value) - Date.now();
                                const delay = Number.isNaN(ms) ? 0 : Math.min(Math.max(ms, 0), 253402300799999);
                                rateLimitRetryAfterMs = Math.max(rateLimitRetryAfterMs ?? 0, Math.ceil(delay));
                            }}
                        }}
                        if ({detailed}) {{
                            const headers = Object.fromEntries({response_headers}
                                .map(name => [name, response.headers.get(name)])
                                .filter(([, value]) => value !== null && value.length <= 256));
                            log(id, "response", {{ status: response.status, duration: performance.now() - started, headers }});
                        }}
                        return response;
                    }} catch (error) {{
                        log(id, "failed", {{ duration: performance.now() - started }});
                        throw error;
                    }}
                }};
            }})();
            const result = await (async () => {{ {script} }})();
            return {{ result, rateLimitRetryAfterMs }};"#
        )
    }

    fn id(&self) -> Option<u64> {
        self.0.as_ref().map(|step| step.id)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReaderEvent {
    step: u64,
    request: u32,
    timestamp: u64,
    detail: ReaderEventKind,
}

#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
enum ReaderEventKind {
    Request { method: ReaderMethod },
    Response {
        status: u16,
        duration: f64,
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
    Failed { duration: f64 },
}

#[derive(Debug, Deserialize)]
enum ReaderMethod {
    #[serde(rename = "GET")]
    Get,
    #[serde(rename = "POST")]
    Post,
}

#[derive(Clone, Default)]
pub(super) struct ComcTrace(Arc<Mutex<Option<Timeline>>>);

struct Timeline {
    started: Instant,
    next_id: u64,
    pending: BTreeMap<u64, RequestHop>,
    scan: ScanStepTrace,
    statuses: BTreeMap<u32, usize>,
}

struct RequestHop {
    started: Instant,
    number: u32,
    method: &'static str,
    target: String,
    sent: bool,
    response_seen: bool,
}

impl RequestHop {
    fn new(request: &URIRequest, number: u32) -> Self {
        let method = match request.http_method().as_deref() {
            Some("GET") => "GET",
            Some("POST") => "POST",
            Some("OPTIONS") => "OPTIONS",
            Some("HEAD") => "HEAD",
            _ => "OTHER",
        };
        Self {
            started: Instant::now(),
            number,
            method,
            target: endpoint(request.uri().as_deref().unwrap_or_default()),
            sent: false,
            response_seen: false,
        }
    }
}

impl ComcTrace {
    pub(super) fn begin(&self) {
        if std::env::var("OVERLAY_FORGE_COMC_TRACE").as_deref() != Ok("1")
            || TRACE_USED.swap(true, Ordering::Relaxed)
        {
            return;
        }
        if let Ok(mut active) = self.0.lock() {
            let timeline = Timeline {
                started: Instant::now(),
                next_id: 1,
                pending: BTreeMap::new(),
                scan: ScanStepTrace::default(),
                statuses: BTreeMap::new(),
            };
            timeline.log(format_args!("== sign-in trace started"));
            *active = Some(timeline);
        }
    }

    pub(super) fn begin_scan(&self, scan: &ScanStepTrace) {
        if scan.id().is_none() {
            return;
        }
        if let Ok(mut active) = self.0.lock() {
            *active = Some(Timeline {
                started: Instant::now(),
                next_id: 1,
                pending: BTreeMap::new(),
                scan: scan.clone(),
                statuses: BTreeMap::new(),
            });
        }
    }

    pub(super) fn end_scan(&self) {
        if let Ok(mut active) = self.0.lock() {
            if let Some(timeline) = active.take() {
                timeline.log(format_args!(
                    "http_summary requests={} pending={} statuses={:?}",
                    timeline.next_id - 1,
                    timeline.pending.len(),
                    timeline.statuses
                ));
            }
        }
    }

    pub(super) fn attach_scan(&self, view: &WebView, world: &str) {
        self.attach(view);
        if let Some(manager) = view.user_content_manager() {
            let trace = self.clone();
            manager.connect_script_message_received(Some(SCAN_MESSAGE), move |_, result| {
                let Some(event) = result
                    .js_value()
                    .and_then(|value| value.to_json(0))
                    .filter(|json| json.len() <= READER_EVENT_LIMIT)
                    .and_then(|json| serde_json::from_str::<ReaderEvent>(&json).ok())
                else {
                    return;
                };
                trace.record(|timeline| timeline.reader_event(event));
            });
            let _ = manager.register_script_message_handler_in_world(SCAN_MESSAGE, world);
        }
    }

    pub(super) fn end(&self, reason: &'static str) {
        if let Ok(mut active) = self.0.lock() {
            if let Some(timeline) = active.take() {
                timeline.snapshot("end");
                timeline.log(format_args!("== sign-in trace ended ({reason})"));
            }
        }
    }

    pub(super) fn mark(&self, event: &'static str) {
        self.record(|timeline| timeline.log(format_args!("== {event}")));
    }

    pub(super) fn navigation(&self, url: &Url, allowed: bool) -> bool {
        if !allowed {
            self.record(|timeline| {
                timeline.log(format_args!("!! navigation blocked {}", target(url)));
            });
        }
        allowed
    }

    fn record<T>(&self, event: impl FnOnce(&mut Timeline) -> T) -> Option<T> {
        let mut active = self.0.lock().ok()?;
        Some(event(active.as_mut()?))
    }

    pub(super) fn attach(&self, view: &WebView) {
        let trace = self.clone();
        view.connect_resource_load_started(move |_, resource, request| {
            if request.http_method().is_none() {
                return;
            }
            let Some((id, first, scan)) = trace.record(|timeline| {
                let first = timeline.next_id == 1;
                (timeline.start_request(request), first, timeline.scan.clone())
            }) else {
                return;
            };
            let step = scan.id();
            if first {
                let trace = trace.clone();
                glib::timeout_add_local(STALL_INTERVAL, move || {
                    match trace.record(|timeline| {
                        if timeline.scan.id() == step {
                            timeline.snapshot("interval");
                            true
                        } else {
                            false
                        }
                    }) {
                        Some(true) => glib::ControlFlow::Continue,
                        _ => glib::ControlFlow::Break,
                    }
                });
            }
            trace.attach_resource(resource, id, scan);
        });

        let trace = self.clone();
        view.connect_load_changed(move |view, phase| {
            let state = match phase {
                LoadEvent::Started => "started",
                LoadEvent::Committed => "committed",
                LoadEvent::Finished => "finished",
                _ => return,
            };
            trace.record(|timeline| {
                if state != "started" || timeline.scan.id().is_some() {
                    let uri = view.uri().unwrap_or_default();
                    timeline.log(format_args!("== document {state} {}", endpoint(&uri)));
                }
            });
        });

        let trace = self.clone();
        view.connect_load_failed_with_tls_errors(move |_, uri, _, errors| {
            trace.record(|timeline| {
                timeline.log(format_args!(
                    "!! TLS {} certificate-flags={:#x}",
                    endpoint(uri),
                    errors.bits()
                ));
            });
            false
        });
    }

    fn attach_resource(&self, resource: &WebResource, id: u64, scan: ScanStepTrace) {
        // Keep the originating scan step even if the detailed timeline has ended.
        if scan.id().is_some() {
            let reported = Arc::new(AtomicBool::new(false));
            let observe = move |resource: &WebResource| {
                let Some(response) = resource.response() else { return };
                let status = response.status_code();
                if !(400..600).contains(&status) || reported.swap(true, Ordering::Relaxed) {
                    return;
                }
                let comc = is_comc_response(response.uri().as_deref().unwrap_or_default());
                if status != 429 || !comc {
                    scan.log_http_event(
                        "comc-resource-http",
                        format_args!("request={id} status={status} comc_origin={comc}"),
                    );
                    return;
                }
                if let Some(headers) = response.http_headers() {
                    if scan.detailed() {
                        let fields = header_fields(RESPONSE_HEADERS, |name| headers.one(name).map(|v| v.to_string()));
                        if !fields.is_empty() {
                            scan.log(format_args!("<< #{id} rate-limit headers {}", fields.join(" | ")));
                        }
                    }
                    let wait = headers.one("retry-after")
                        .map_or(0, |value| retry_after_ms(value.as_str()));
                    scan.observe_rate_limit(wait, "web_resource");
                } else {
                    scan.observe_rate_limit(0, "web_resource");
                }
            };
            let notify = observe.clone();
            resource.connect_response_notify(move |resource| notify(resource));
            let failed = observe.clone();
            resource.connect_failed(move |resource, _| failed(resource));
            resource.connect_finished(move |resource| observe(resource));
        }

        let trace = self.clone();
        // The initial send has no redirect response. Read the nullable signal
        // argument through GLib because the generated binding expects a response.
        resource.connect_local("sent-request", false, move |values| {
            if let (Ok(request), Ok(redirect)) = (
                values[1].get::<URIRequest>(),
                values[2].get::<Option<URIResponse>>(),
            ) {
                trace.record(|timeline| timeline.sent(id, &request, redirect.as_ref()));
            }
            None
        });

        let trace = self.clone();
        resource.connect_response_notify(move |resource| {
            if let Some(response) = resource.response() {
                trace.record(|timeline| timeline.response(id, &response));
            }
        });

        let trace = self.clone();
        resource.connect_failed(move |resource, error| {
            let outcome = if error.matches(NetworkError::Cancelled) {
                "cancelled"
            } else if error.matches(NetworkError::Transport) {
                "failed (transport)"
            } else {
                "failed (load)"
            };
            trace.record(|timeline| {
                if let Some(response) = resource.response() {
                    timeline.response(id, &response);
                }
                timeline.finish_request(id, outcome);
            });
        });

        let trace = self.clone();
        resource.connect_finished(move |resource| {
            let response = resource.response();
            let hop = trace
                .record(|timeline| {
                    if let Some(response) = response.as_ref() {
                        timeline.response(id, response);
                    }
                    // WebKit also emits finished after failed, which already removed this request.
                    let hop = timeline.finish_request(id, "completed");
                    if timeline.scan.id().is_none() {
                        hop
                    } else {
                        None
                    }
                })
                .flatten();
            if let (Some(hop), Some(response)) = (hop, response) {
                trace.summarize_body(resource, &response, id, hop.number);
            }
        });
    }

    fn summarize_body(&self, resource: &WebResource, response: &URIResponse, id: u64, hop: u32) {
        if !should_summarize(response) {
            return;
        }
        let trace = self.clone();
        WebResourceExt::data(resource, None::<&gio::Cancellable>, move |result| {
            let marker = match result.as_deref() {
                Ok(bytes) => body_marker(&bytes[..bytes.len().min(BODY_LIMIT)]),
                Err(_) => "unavailable",
            };
            trace.record(|timeline| {
                timeline.log(format_args!("== #{id}.{hop} body-marker={marker}"));
            });
        });
    }
}

fn is_comc_response(uri: &str) -> bool {
    Url::parse(uri).is_ok_and(|url| {
        url.scheme() == "https" && url.host_str().is_some_and(|host| {
            host == "comc.com" || host.ends_with(".comc.com")
        })
    })
}

pub(super) fn retry_after_ms(header: &str) -> u64 {
    let header = header.trim();
    let delay = if let Ok(seconds) = header.parse::<u64>() {
        Duration::from_secs(seconds)
    } else {
        httpdate::parse_http_date(header).ok()
            .and_then(|when| when.duration_since(SystemTime::now()).ok())
            .unwrap_or_default()
    };
    delay.as_millis().min(253_402_300_799_999) as u64
}

impl Timeline {
    fn log(&self, event: std::fmt::Arguments<'_>) {
        if self.scan.id().is_some() {
            self.scan.log(event);
        } else {
            eprintln!(
                "comc-wire +{}ms {event}",
                self.started.elapsed().as_millis()
            );
        }
    }

    fn start_request(&mut self, request: &URIRequest) -> u64 {
        let id = if self.scan.id().is_some() {
            NEXT_SCAN_REQUEST_ID.fetch_add(1, Ordering::Relaxed)
        } else {
            self.next_id
        };
        self.next_id += 1;
        let hop = RequestHop::new(request, 1);
        self.log(format_args!(
            ">> #{id}.1 started {} {}",
            hop.method, hop.target
        ));
        self.pending.insert(id, hop);
        id
    }

    fn sent(&mut self, id: u64, request: &URIRequest, redirect: Option<&URIResponse>) {
        let Some(previous) = self.pending.remove(&id) else {
            return;
        };
        let number = if let Some(response) = redirect {
            if !previous.response_seen {
                self.log_response(id, previous.number, response);
            }
            self.log(format_args!(
                "<< #{id}.{} redirected HTTP {} after {}ms to {}",
                previous.number,
                response.status_code(),
                previous.started.elapsed().as_millis(),
                endpoint(request.uri().as_deref().unwrap_or_default())
            ));
            previous.number + 1
        } else {
            previous.number
        };
        let mut hop = RequestHop::new(request, number);
        if redirect.is_none() {
            hop.started = previous.started;
            hop.response_seen = previous.response_seen;
        }
        hop.sent = true;
        self.log(format_args!(
            ">> #{id}.{number} sent {} {}",
            hop.method, hop.target
        ));
        if self.scan.id().is_none() || request.uri().as_deref().is_some_and(is_diagnostic_host) {
            if let Some(headers) = request.http_headers() {
                log_headers(self, ">>", id, number, REQUEST_HEADERS, |name| {
                    headers.one(name).map(|value| value.to_string())
                });
            }
        }
        self.pending.insert(id, hop);
    }

    fn response(&mut self, id: u64, response: &URIResponse) {
        let Some(hop) = self.pending.get_mut(&id) else {
            return;
        };
        if hop.response_seen {
            return;
        }
        hop.response_seen = true;
        let number = hop.number;
        self.log_response(id, number, response);
    }

    fn log_response(&mut self, id: u64, number: u32, response: &URIResponse) {
        let uri = response.uri().unwrap_or_default();
        let status = response.status_code();
        if self.scan.id().is_some() {
            *self.statuses.entry(status).or_default() += 1;
        }
        self.log(format_args!(
            "<< #{id}.{number} HTTP {status} {}",
            endpoint(&uri)
        ));
        if self.scan.id().is_some() && !is_diagnostic_host(&uri) {
            return;
        }
        if let Some(headers) = response.http_headers() {
            log_headers(self, "<<", id, number, RESPONSE_HEADERS, |name| {
                headers.one(name).map(|value| value.to_string())
            });
            if self.scan.id().is_none() && (300..400).contains(&status) {
                if let Some(location) = headers.one("location") {
                    let destination = Url::parse(&uri)
                        .and_then(|base| base.join(&location))
                        .map_or_else(|_| "[unknown target]".into(), |url| target(&url));
                    self.log(format_args!("<< #{id}.{number} location: {destination}"));
                }
            }
        }
    }

    fn reader_event(&self, event: ReaderEvent) {
        if self.scan.id() != Some(event.step) {
            return;
        }
        let ReaderEvent {
            request,
            timestamp,
            detail,
            ..
        } = event;
        match detail {
            ReaderEventKind::Request { method } => self.log(format_args!(
                "reader_request id={request} browser_ts_ms={timestamp} method={method:?}"
            )),
            ReaderEventKind::Response { status, duration, headers } => {
                self.log(format_args!(
                    "reader_response id={request} browser_ts_ms={timestamp} HTTP {status} duration_ms={duration:.1}"
                ));
                let fields = header_fields(RESPONSE_HEADERS, |name| headers.get(name).cloned());
                if !fields.is_empty() {
                    self.log(format_args!("reader_response id={request} headers {}", fields.join(" | ")));
                }
            }
            ReaderEventKind::Failed { duration } => self.log(format_args!(
                "reader_failed id={request} browser_ts_ms={timestamp} duration_ms={duration:.1}"
            )),
        }
    }

    fn finish_request(&mut self, id: u64, outcome: &str) -> Option<RequestHop> {
        let hop = self.pending.remove(&id)?;
        self.log(format_args!(
            "== #{id}.{} {outcome} after {}ms {} {}",
            hop.number,
            hop.started.elapsed().as_millis(),
            hop.method,
            hop.target
        ));
        Some(hop)
    }

    fn snapshot(&self, reason: &str) {
        self.log(format_args!(
            "== {reason} snapshot pending={}",
            self.pending.len()
        ));
        let max_details = if self.scan.id().is_some() {
            20
        } else {
            usize::MAX
        };
        for (id, hop) in self.pending.iter().take(max_details) {
            let state = if hop.response_seen {
                "response-received"
            } else if hop.sent {
                "sent"
            } else {
                "started"
            };
            self.log(format_args!(
                "== #{id}.{} pending after {}ms {state} {} {}",
                hop.number,
                hop.started.elapsed().as_millis(),
                hop.method,
                hop.target
            ));
        }
    }
}

fn is_diagnostic_host(uri: &str) -> bool {
    is_comc_response(uri) || Url::parse(uri).ok()
        .and_then(|url| known_host(&url)).is_some()
}

fn log_headers(
    timeline: &Timeline,
    direction: &str,
    id: u64,
    hop: u32,
    names: &[&str],
    get: impl Fn(&str) -> Option<String>,
) {
    if timeline.scan.id().is_some() && !timeline.scan.detailed() {
        return;
    }
    let fields = header_fields(names, get);
    if fields.is_empty() {
        return;
    }
    if timeline.scan.id().is_some() {
        timeline.log(format_args!("{direction} #{id}.{hop} headers {}", fields.join(" | ")));
    } else {
        for field in fields {
            timeline.log(format_args!("{direction} #{id}.{hop} {field}"));
        }
    }
}

fn header_fields(names: &[&str], get: impl Fn(&str) -> Option<String>) -> Vec<String> {
    names.iter().filter_map(|name| {
        let value = get(name)?;
        let value = diagnostic_header_value(name, value.trim())?;
        Some(format!("{name}: {value}"))
    }).collect()
}

fn numeric_header(value: &str) -> bool {
    !value.is_empty() && value.len() <= 20
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value.parse::<u64>().is_ok()
}

fn diagnostic_header_value(name: &str, value: &str) -> Option<String> {
    if value.len() > 256 || !value.is_ascii() || value.bytes().any(|byte| byte.is_ascii_control()) {
        return None;
    }
    let safe = match name {
        "retry-after" | "x-ratelimit-retry-after" => {
            (numeric_header(value) || httpdate::parse_http_date(value).is_ok()).then_some(value)
        }
        "date" | "expires" | "last-modified" => {
            httpdate::parse_http_date(value).is_ok().then_some(value)
        }
        "age" => numeric_header(value).then_some(value),
        "ratelimit" | "ratelimit-policy" | "ratelimit-limit" | "ratelimit-remaining" |
        "ratelimit-reset" | "x-ratelimit-limit" | "x-ratelimit-remaining" | "x-ratelimit-reset" => {
            if numeric_header(value) {
                return Some(value.into());
            }
            if matches!(name, "ratelimit-reset" | "x-ratelimit-reset") && httpdate::parse_http_date(value).is_ok() {
                return Some(value.into());
            }
            // Structured rate-limit headers can contain opaque policy and
            // partition identifiers. Keep only numeric quota/window parameters.
            let groups: Vec<String> = value.split(',').filter_map(|group| {
                let fields: Vec<&str> = group.split(';').map(str::trim).filter(|field| {
                    numeric_header(field) || field.split_once('=').is_some_and(|(key, number)| {
                        matches!(key.trim(), "q" | "r" | "t" | "w" | "limit" | "remaining" | "reset" | "burst")
                            && numeric_header(number.trim())
                    })
                }).collect();
                (!fields.is_empty()).then(|| fields.join(";"))
            }).collect();
            return (!groups.is_empty()).then(|| groups.join(","));
        }
        "cache-control" => {
            let fields: Vec<&str> = value.split(',').map(str::trim).filter(|field| {
                matches!(*field, "no-cache" | "no-store" | "private" | "public" | "must-revalidate" | "proxy-revalidate" | "immutable" | "no-transform")
                    || field.split_once('=').is_some_and(|(key, number)| {
                        matches!(key.trim(), "max-age" | "s-maxage" | "stale-while-revalidate" | "stale-if-error")
                            && numeric_header(number.trim())
                    })
            }).collect();
            return (!fields.is_empty()).then(|| fields.join(", "));
        }
        "cf-cache-status" => matches!(value, "HIT" | "MISS" | "DYNAMIC" | "BYPASS" |
            "EXPIRED" | "STALE" | "UPDATING" | "REVALIDATED" | "NONE" | "UNKNOWN").then_some(value),
        "server" => match value.to_ascii_lowercase().as_str() {
            "cloudflare" => Some("cloudflare"),
            "nginx" => Some("nginx"),
            "apache" => Some("apache"),
            _ if value.starts_with("Microsoft-IIS/") => Some("Microsoft-IIS"),
            _ => Some("other"),
        },
        "content-encoding" => matches!(value, "gzip" | "br" | "deflate" | "zstd" | "identity").then_some(value),
        "sec-fetch-mode" => matches!(value, "cors" | "navigate" | "no-cors" | "same-origin" | "websocket").then_some(value),
        "sec-fetch-site" => matches!(value, "same-origin" | "same-site" | "cross-site" | "none").then_some(value),
        _ => header_value(name, value),
    };
    safe.map(str::to_owned)
}

fn header_value<'a>(name: &str, value: &'a str) -> Option<&'a str> {
    match name {
        "content-type" => {
            // Parameters may include arbitrary values such as multipart boundaries.
            let mime = value.split(';').next()?.trim();
            match mime {
                "text/html"
                | "text/plain"
                | "text/css"
                | "text/javascript"
                | "application/javascript"
                | "application/json"
                | "application/wasm"
                | "application/octet-stream"
                | "application/x-www-form-urlencoded"
                | "multipart/form-data"
                | "image/svg+xml"
                | "image/png"
                | "image/jpeg"
                | "image/gif"
                | "image/webp"
                | "image/x-icon"
                | "font/woff"
                | "font/woff2" => Some(mime),
                _ => Some("other"),
            }
        }
        "content-length" => (value.len() <= 20 && value.bytes().all(|byte| byte.is_ascii_digit()))
            .then_some(value)
            .filter(|value| value.parse::<u64>().is_ok()),
        "cf-ray" => {
            let (id, datacenter) = value.split_once('-').unwrap_or((value, ""));
            (id.len() == 16
                && id.bytes().all(|byte| byte.is_ascii_hexdigit())
                && (datacenter.is_empty()
                    || (datacenter.len() == 3
                        && datacenter.bytes().all(|byte| byte.is_ascii_uppercase()))))
            .then_some(value)
        }
        "cf-mitigated" if value == "challenge" => Some(value),
        "sec-fetch-dest"
            if matches!(
                value,
                "document" | "empty" | "font" | "iframe" | "image" | "script" | "style" | "worker"
            ) =>
        {
            Some(value)
        }
        _ => None,
    }
}

fn endpoint(raw: &str) -> String {
    Url::parse(raw).map_or_else(|_| "[unknown target]".into(), |url| target(&url))
}

fn target(url: &Url) -> String {
    let Some(host) = known_host(url) else {
        return match (url.scheme(), url.path()) {
            ("https", _) => "[other HTTPS host]",
            ("about", "blank") => "[about:blank]",
            ("about", "srcdoc") => "[about:srcdoc]",
            ("blob", _) => "[blob target]",
            ("data", _) => "[data target]",
            _ => "[other non-HTTPS target]",
        }
        .into();
    };
    let path = url.path();
    let route = match path {
        "/" | "/Account/Login" | "/Manage/" | "/Manage/Inventory" | "/signin-oidc" => path,
        "/turnstile/v0/api.js" if host == "challenges.cloudflare.com" => path,
        _ if path.starts_with("/cdn-cgi/challenge-platform/") => challenge_route(path),
        _ if host == "www.comc.com" && path.starts_with("/Cards/Hockey,sr") => {
            "/Cards/Hockey,[recently-added]"
        }
        _ if host == "www.comc.com" && path.starts_with("/Cards/") => "/Cards/[redacted]",
        _ if host == "www.comc.com" && path.starts_with("/item/") => "/item/[redacted]",
        _ if host == "signin.comc.com" && path.ends_with("/oauth2/v2.0/authorize") => {
            "/[redacted]/oauth2/v2.0/authorize"
        }
        _ if host == "signin.comc.com" && path.ends_with("/SelfAsserted") => {
            "/[redacted]/SelfAsserted"
        }
        _ if host == "signin.comc.com"
            && path.ends_with("/api/CombinedSigninAndSignup/confirmed") =>
        {
            "/[redacted]/api/CombinedSigninAndSignup/confirmed"
        }
        _ => "/[redacted]",
    };
    format!("{host}{route}")
}

fn known_host(url: &Url) -> Option<&'static str> {
    if url.scheme() != "https" {
        return None;
    }
    match url.host_str()? {
        "www.comc.com" => Some("www.comc.com"),
        "signin.comc.com" => Some("signin.comc.com"),
        "challenges.cloudflare.com" => Some("challenges.cloudflare.com"),
        _ => None,
    }
}

fn challenge_route(path: &str) -> &'static str {
    let mut parts = path
        .trim_start_matches("/cdn-cgi/challenge-platform/")
        .split('/');
    let first = parts.next();
    let family = if first == Some("h") {
        parts.nth(1)
    } else {
        first
    };
    match family {
        Some("orchestrate") => "/cdn-cgi/challenge-platform/[redacted]/orchestrate",
        Some("flow") => "/cdn-cgi/challenge-platform/[redacted]/flow",
        Some("jsd") => "/cdn-cgi/challenge-platform/[redacted]/jsd",
        Some("turnstile") => "/cdn-cgi/challenge-platform/[redacted]/turnstile",
        _ => "/cdn-cgi/challenge-platform/[redacted]",
    }
}

fn should_summarize(response: &URIResponse) -> bool {
    if response.content_length() > BODY_LIMIT as u64
        || response.mime_type().as_deref() != Some("text/html")
        || response
            .uri()
            .and_then(|uri| Url::parse(&uri).ok())
            .and_then(|url| known_host(&url))
            .is_none()
    {
        return false;
    }
    response.status_code() >= 400
        || response
            .http_headers()
            .and_then(|headers| headers.one("cf-mitigated"))
            .as_deref()
            == Some("challenge")
}

fn body_marker(bytes: &[u8]) -> &'static str {
    let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    for (needle, marker) in [
        ("error code: 1020", "cloudflare-1020"),
        ("error code: 1015", "cloudflare-1015"),
        ("verifying you are human", "verifying-human"),
        ("verifying", "verifying"),
        ("<title>just a moment", "just-a-moment"),
        ("<title>attention required", "attention-required"),
        ("access denied", "access-denied"),
    ] {
        if text.contains(needle) {
            return marker;
        }
    }
    "none-recognized"
}
