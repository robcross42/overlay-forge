use reqwest::{blocking::Client, redirect::Policy, Url};
use serde::Serialize;
use serde_json::Value;
use std::{
    io::Read,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};

pub const ROOT: &str = "https://www.upperdeckepack.com";
pub const BROWSE: &str = "/Store/api/Store/Browse";
pub const PRODUCTS: &str = "/Store/api/Store/Products";
pub const DETAILS: &str = "/Store/api/Store/GetFullProductDetailsById";
pub const MAX_BODY: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}
impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
    pub fn schema(message: impl Into<String>) -> Self {
        Self::new("schema_changed", message)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
pub type Result<T> = std::result::Result<T, Error>;

pub struct Response {
    pub value: Value,
    pub source_date: Option<String>,
}
// This boundary accepts only public, read-only catalog operations. A future
// authenticated client must have a separate jar and never persist user responses.
pub trait CatalogClient {
    fn request(
        &mut self,
        path: &str,
        body: Option<&Value>,
        id: Option<&str>,
        cancel: &AtomicBool,
    ) -> Result<Response>;
}
pub struct PublicStoreClient {
    client: Client,
}
fn allowed_redirect(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("www.upperdeckepack.com")
        && url.port_or_known_default() == Some(443)
}
impl PublicStoreClient {
    pub fn new(user_agent: &str) -> Result<Self> {
        let client = Client::builder()
            .https_only(true)
            .cookie_store(true)
            .redirect(Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 || !allowed_redirect(attempt.url()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .referer(false)
            .user_agent(user_agent)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| Error::new("client", "Could not initialize native HTTPS client."))?;
        Ok(Self { client })
    }
}
pub fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::SeqCst) {
        Err(Error::new(
            "cancelled",
            "Sync cancelled; completed products are saved.",
        ))
    } else {
        Ok(())
    }
}
fn pause(duration: Duration, cancel: &AtomicBool) -> Result<()> {
    let start = std::time::Instant::now();
    while start.elapsed() < duration {
        check_cancel(cancel)?;
        std::thread::sleep(Duration::from_millis(50).min(duration.saturating_sub(start.elapsed())));
    }
    check_cancel(cancel)
}
fn retry_delay(value: Option<&str>, attempt: u32) -> Result<Duration> {
    let explicit = value.and_then(|s| {
        s.parse::<u64>().ok().map(Duration::from_secs).or_else(|| {
            httpdate::parse_http_date(s)
                .ok()
                .map(|d| d.duration_since(SystemTime::now()).unwrap_or_default())
        })
    });
    let delay = explicit.unwrap_or(Duration::from_secs(1 << attempt));
    if delay > Duration::from_secs(60) {
        return Err(Error::new(
            "rate_limited",
            "Provider requested a long retry delay. Sync stopped; try again later.",
        ));
    }
    Ok(delay)
}
impl CatalogClient for PublicStoreClient {
    fn request(
        &mut self,
        path: &str,
        body: Option<&Value>,
        id: Option<&str>,
        cancel: &AtomicBool,
    ) -> Result<Response> {
        if !matches!(
            (path, body.is_some(), id.is_some()),
            (BROWSE | PRODUCTS, true, false) | (DETAILS, false, true)
        ) {
            return Err(Error::new("request", "Unsupported catalog operation."));
        }
        let mut url = Url::parse(&format!("{ROOT}{path}")).expect("constant provider URL");
        if let Some(id) = id {
            super::validate_id(id)?;
            url.query_pairs_mut().append_pair("productId", id);
        }
        for attempt in 0..3 {
            // One in-flight request, paced including retries. No automatic poller.
            pause(Duration::from_millis(350), cancel)?;
            let request = match body {
                Some(body) => self.client.post(url.clone()).json(body),
                None => self.client.get(url.clone()),
            }
            .header("Accept", "application/json");
            let trace = crate::diagnostics::Trace::begin(&request);
            if let Some(body) = body {
                trace.request_payload(body);
            }
            let response = match trace.send(request) {
                Ok(response) => response,
                Err(error) => {
                    if attempt < 2 && (error.is_timeout() || error.is_connect()) {
                        pause(retry_delay(None, attempt)?, cancel)?;
                        continue;
                    }
                    return Err(Error::new(
                        "network",
                        "Provider connection failed or timed out. Check connectivity and retry.",
                    ));
                }
            };
            let status = response.status().as_u16();
            if (status == 429 || (500..600).contains(&status)) && attempt < 2 {
                let delay = retry_delay(
                    response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok()),
                    attempt,
                )?;
                pause(delay, cancel)?;
                continue;
            }
            if !(200..300).contains(&status) {
                let code = match status {
                    401 => "session_expired",
                    403 => "access_denied",
                    404 => "not_found",
                    429 => "rate_limited",
                    _ => "http",
                };
                return Err(Error::new(
                    code,
                    format!(
                        "e-Pack returned HTTP {status}. Previous valid data remains available."
                    ),
                ));
            }
            if !response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.to_ascii_lowercase().contains("application/json"))
            {
                return Err(Error::schema("Expected JSON; received a different content type, possibly a login or error page."));
            }
            let source_date = response
                .headers()
                .get("date")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let mut bytes = Vec::new();
            response
                .take((MAX_BODY + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|_| Error::new("network", "Could not read the provider response."))?;
            check_cancel(cancel)?;
            if bytes.len() > MAX_BODY {
                return Err(Error::schema(
                    "Provider response exceeds the 2 MB safety limit.",
                ));
            }
            let value = serde_json::from_slice(&bytes)
                .map_err(|_| Error::schema("Provider returned invalid JSON."))?;
            trace.payload(crate::diagnostics::Payload::Catalog, &value);
            return Ok(Response { value, source_date });
        }
        Err(Error::new("network", "Retry limit reached."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::cookie::{CookieStore, Jar};
    #[test]
    fn redirects_cannot_leak_session_to_other_origins() {
        for url in [
            "http://www.upperdeckepack.com/",
            "https://evil.test/",
            "https://www.upperdeckepack.com:444/",
        ] {
            assert!(!allowed_redirect(&Url::parse(url).unwrap()));
        }
        assert!(allowed_redirect(&Url::parse(ROOT).unwrap()));
    }
    #[test]
    fn cookie_scope_and_expiry_are_enforced_in_memory() {
        let jar = Jar::default();
        let url = Url::parse(ROOT).unwrap();
        jar.add_cookie_str("fixture=synthetic; Secure; HttpOnly; Path=/Store", &url);
        assert!(jar
            .cookies(&Url::parse(&format!("{ROOT}/Store/api/User/Load")).unwrap())
            .is_some());
        assert!(jar
            .cookies(&Url::parse("https://unrelated.test/Store").unwrap())
            .is_none());
        jar.add_cookie_str("fixture=; Max-Age=0; Path=/Store", &url);
        assert!(jar
            .cookies(&Url::parse(&format!("{ROOT}/Store")).unwrap())
            .is_none());
    }
    #[test]
    fn retry_after_is_respected_without_waiting_indefinitely() {
        assert_eq!(retry_delay(Some("12"), 0).unwrap().as_secs(), 12);
        assert!(retry_delay(Some("120"), 0).is_err());
        assert_eq!(retry_delay(None, 2).unwrap().as_secs(), 4);
        assert!(pause(Duration::from_secs(1), &AtomicBool::new(true)).is_err());
    }
}
