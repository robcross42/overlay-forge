//! Local, bounded diagnostics. Provider bodies cross an explicit field allowlist;
//! authentication material and arbitrary response text never enter the log.
use reqwest::blocking::{RequestBuilder, Response};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

const MAX_FILE: u64 = 2 * 1024 * 1024;
const FILES: usize = 5;
const MAX_LINE: usize = 16 * 1024;
const MAX_TEXT: usize = 256;
const MAX_ROWS: usize = 10;
static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();
static SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Logger {
    directory: Option<PathBuf>,
    error: Option<String>,
}

#[derive(Serialize)]
pub struct Status {
    path: Option<String>,
    error: Option<String>,
    max_bytes_per_file: u64,
    retained_files: usize,
}

fn logger() -> &'static Mutex<Logger> {
    LOGGER.get_or_init(|| Mutex::new(Logger::default()))
}

pub fn initialize(app_data: &Path) {
    if let Ok(mut log) = logger().lock() {
        let directory = app_data.join("logs");
        match fs::create_dir_all(&directory) {
            Ok(()) => log.directory = Some(directory),
            Err(error) => {
                log.error = Some(format!(
                    "Cannot create diagnostic logs ({:?}).",
                    error.kind()
                ))
            }
        }
    }
    event("app_started", json!({"version":env!("CARGO_PKG_VERSION")}));
}

fn epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn bounded(text: &str, limit: usize) -> String {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if end < text.len() {
        format!("{}[truncated]", &text[..end])
    } else {
        text.into()
    }
}

fn write_line(directory: &Path, line: &str, max_file: u64) -> io::Result<()> {
    let path = directory.join("app.log");
    if fs::metadata(&path).map(|m| m.len()).unwrap_or(0) + line.len() as u64 > max_file {
        let oldest = directory.join(format!("app.log.{}", FILES - 1));
        match fs::remove_file(oldest) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        for index in (1..FILES - 1).rev() {
            let source = directory.join(format!("app.log.{index}"));
            if source.exists() {
                fs::rename(source, directory.join(format!("app.log.{}", index + 1)))?;
            }
        }
        if path.exists() {
            fs::rename(&path, directory.join("app.log.1"))?;
        }
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())?;
    file.flush()
}

fn record(direction: &str, id: &str, kind: &str, data: Value) {
    let Ok(mut log) = logger().lock() else {
        return;
    };
    let Some(directory) = log.directory.as_ref() else {
        return;
    };
    let encoded = data.to_string();
    let encoded = if encoded.len() > MAX_LINE - 1024 {
        json!({"truncated":true,"preview":bounded(&encoded, (MAX_LINE - 1024) / 6)}).to_string()
    } else {
        encoded
    };
    let timestamp = httpdate::fmt_http_date(SystemTime::now());
    let line = format!(
        "{timestamp} epoch_ms={} {direction} id={id} {kind} {encoded}\n",
        epoch_ms()
    );
    match write_line(directory, &line, MAX_FILE) {
        Ok(()) => log.error = None,
        Err(error) => {
            log.error = Some(format!(
                "Cannot write diagnostic logs ({:?}).",
                error.kind()
            ))
        }
    }
}

/// Only call with host-created, non-secret fields, never arbitrary provider data.
pub fn event(kind: &'static str, fields: Value) {
    record("--", "app", kind, fields);
}

pub fn browser_event(outbound: bool, kind: &'static str, fields: Value) {
    record(if outbound { ">>" } else { "<<" }, "webview", kind, fields);
}

/// Strip user info, query values and fragments, including OAuth redirects.
pub fn safe_url(input: &str) -> String {
    let Ok(url) = reqwest::Url::parse(input) else {
        return "[invalid URL]".into();
    };
    let path = url.path().to_ascii_lowercase();
    let authentication = url.host_str() == Some("signin.comc.com")
        || path.contains("/auth")
        || path.contains("/login")
        || path.contains("/signin")
        || path.contains("/oauth");
    format!(
        "{}{}",
        url.origin().ascii_serialization(),
        if authentication {
            "[authentication]".into()
        } else {
            bounded(url.path(), 512)
        }
    )
}

pub struct Trace {
    id: String,
    started: Instant,
}

impl Trace {
    pub fn begin(request: &RequestBuilder) -> Self {
        let trace = Self {
            id: format!(
                "{}-{}-{}",
                std::process::id(),
                epoch_ms(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ),
            started: Instant::now(),
        };
        let metadata = request.try_clone().and_then(|r| r.build().ok()).map(|r| {
            let query: Map<String,Value> = r.url().query_pairs().filter_map(|(key,value)| {
                // Query values are recorded only for known numeric navigation fields.
                (["page","limit","offset","productId","w"].contains(&key.as_ref())
                    && !value.is_empty() && value.len() <= 32 && value.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| (key.into_owned(), json!(value)))
            }).collect();
            json!({"method":r.method().as_str(),"url":safe_url(r.url().as_str()),"query":query,"body":"[not captured]","headers":"[not captured]"})
        }).unwrap_or_else(|| json!({"request":"[streaming or unavailable]","body":"[not captured]","headers":"[not captured]"}));
        record(">>", &trace.id, "http_request", metadata);
        trace
    }

    pub fn send(&self, request: RequestBuilder) -> reqwest::Result<Response> {
        let result = request.send();
        match &result {
            Ok(response) => record(
                "<<",
                &self.id,
                "http_response",
                json!({
                    "status":response.status().as_u16(),"url":safe_url(response.url().as_str()),
                    "elapsed_ms":self.started.elapsed().as_millis(),"content_length":response.content_length(),
                    "content_type":response.headers().get("content-type").and_then(|h|h.to_str().ok()).map(|s|bounded(s,128)),
                }),
            ),
            Err(error) => record(
                "<<",
                &self.id,
                "http_failure",
                json!({
                    "elapsed_ms":self.started.elapsed().as_millis(),
                    "reason":if error.is_timeout(){"timeout"}else if error.is_connect(){"connection"}else{"transport"},
                }),
            ),
        }
        result
    }

    pub fn payload(&self, source: Payload, value: &Value) {
        record(
            "<<",
            &self.id,
            "http_payload",
            json!({"data":select_fields(value, source, 0),"array_sample_limit":MAX_ROWS,"elapsed_ms":self.started.elapsed().as_millis()}),
        );
    }

    pub fn request_payload(&self, value: &Value) {
        record(
            ">>",
            &self.id,
            "http_payload",
            json!({"data":select_fields(value, Payload::Catalog, 0)}),
        );
    }
}

pub fn send_private(request: RequestBuilder) -> reqwest::Result<Response> {
    Trace::begin(&request).send(request)
}

#[derive(Clone, Copy)]
pub enum Payload {
    Catalog,
    Ebay,
    Collection,
}

fn select_fields(value: &Value, source: Payload, depth: u8) -> Value {
    if depth > 6 {
        return json!("[depth limit]");
    }
    match value {
        Value::Object(fields) => {
            let mut output = Map::new();
            let mut omitted = 0;
            for (key, value) in fields {
                let allowed = match source {
                    Payload::Ebay => [
                        "total",
                        "itemSummaries",
                        "itemId",
                        "title",
                        "price",
                        "currentBidPrice",
                        "value",
                        "currency",
                        "bidCount",
                        "buyingOptions",
                    ]
                    .contains(&key.as_str()),
                    Payload::Catalog => [
                        "success",
                        "Pages",
                        "TotalItems",
                        "ProductIds",
                        "SelectedFilters",
                        "genre",
                        "Sort",
                        "Wishlist",
                        "Products",
                        "ProductId",
                        "ProductID",
                        "ItemId",
                        "Title",
                        "Price",
                        "Currency",
                        "StoreItems",
                        "IsInStock",
                        "Availability",
                        "IsCurrentlyAvailable",
                        "ReleaseDate",
                        "page",
                        "pageSize",
                        "Page",
                        "PageSize",
                        "categoryId",
                        "CategoryId",
                    ]
                    .contains(&key.as_str()),
                    Payload::Collection => [
                        "success",
                        "DisplayCards",
                        "Pages",
                        "TotalItems",
                        "ResultCount",
                        "Cards",
                        "cards",
                        "TotalPages",
                        "totalPages",
                        "Page",
                        "page",
                        "TotalCount",
                        "totalCount",
                        "TemplateId",
                        "CardTemplate",
                        "CardTemplateID",
                        "DisplayName",
                        "DisplayDetails",
                        "ProductID",
                        "PlayerName",
                        "InsertName",
                        "CardNumber",
                        "Owned",
                        "NumInSeries",
                        "FormNumber",
                    ]
                    .contains(&key.as_str()),
                };
                if allowed {
                    output.insert(key.clone(), select_fields(value, source, depth + 1));
                } else {
                    omitted += 1;
                }
            }
            if omitted > 0 {
                output.insert("_omitted_fields".into(), json!(omitted));
            }
            Value::Object(output)
        }
        Value::Array(rows) => {
            json!({"count":rows.len(),"sample":rows.iter().take(MAX_ROWS).map(|v|select_fields(v,source,depth+1)).collect::<Vec<_>>(),"truncated":rows.len()>MAX_ROWS})
        }
        Value::String(s) => json!(bounded(s, MAX_TEXT)),
        other => other.clone(),
    }
}

#[tauri::command]
pub fn diagnostics_status() -> Result<Status, String> {
    let log = logger()
        .lock()
        .map_err(|_| "Diagnostic logger unavailable.")?;
    Ok(Status {
        path: log
            .directory
            .as_ref()
            .map(|p| p.join("app.log").to_string_lossy().into_owned()),
        error: log.error.clone(),
        max_bytes_per_file: MAX_FILE,
        retained_files: FILES,
    })
}

#[tauri::command]
pub fn diagnostics_open_folder(app: tauri::AppHandle) -> Result<(), String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|_| "App data unavailable.")?
        .join("logs");
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(directory)
            .spawn()
            .map_err(|_| "Cannot open log folder.")?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = directory;
        Err("Log folder opening is available on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authentication_urls_and_unknown_fields_never_retain_secrets() {
        let url = safe_url("https://user:password@signin.comc.com/tenant/token?code=secret#token");
        assert_eq!(url, "https://signin.comc.com[authentication]");
        let value = select_fields(&json!({"total":1,"access_token":"secret","password":"secret","itemSummaries":[{"itemId":"synthetic-1","price":{"value":"275.00","currency":"USD"},"seller":{"email":"secret"},"futureSecret":"secret"}]}),Payload::Ebay,0).to_string();
        assert!(!value.contains("secret"));
        assert!(value.contains("275.00"));
        assert!(value.contains("synthetic-1"));
    }
    #[test]
    fn payload_sampling_and_text_are_bounded_without_broken_unicode() {
        let data = json!({"itemSummaries":(0..20).map(|_|json!({"title":"é".repeat(1000)})).collect::<Vec<_>>()});
        let selected = select_fields(&data, Payload::Ebay, 0);
        assert_eq!(selected["itemSummaries"]["count"], 20);
        assert_eq!(
            selected["itemSummaries"]["sample"]
                .as_array()
                .unwrap()
                .len(),
            MAX_ROWS
        );
        assert_eq!(selected["itemSummaries"]["truncated"], true);
        assert!(selected.to_string().len() < MAX_LINE);
    }
    #[test]
    fn rotation_keeps_only_the_configured_files_and_plain_text_directions() {
        let root = tempfile::tempdir().unwrap();
        for _ in 0..20 {
            write_line(
                root.path(),
                "UTC >> id=1 request {}\nUTC << id=1 response {}\n",
                60,
            )
            .unwrap();
        }
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), FILES);
        let text = fs::read_to_string(root.path().join("app.log")).unwrap();
        assert!(text.contains(">> id=1"));
        assert!(text.contains("<< id=1"));
    }
    #[test]
    fn unwritable_log_is_an_error_without_panicking() {
        let root = tempfile::tempdir().unwrap();
        let blocked = root.path().join("blocked");
        fs::write(&blocked, "synthetic").unwrap();
        assert!(write_line(&blocked, "line\n", 60).is_err());
    }
}
