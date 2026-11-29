//! Account traffic is isolated from public catalog snapshots and IPC payloads.
//! Saved credentials use a dedicated DPAPI boundary; responses expose status only.
use super::http::{Error, Result, MAX_BODY, ROOT};
use reqwest::{
    blocking::{multipart::Form, Client, Response},
    redirect::Policy,
    Url,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

const IDENTITY: &str = "/auth/Auth/LoginForIdentity";
const LOGIN: &str = "/auth/Auth/Login";
const USER_LOAD: &str = "/Store/api/User/Load";
const STORE: &str = "https://www.upperdeckepack.com/Store/";

// Intentionally neither Debug nor Serialize.
pub struct Credentials {
    email: Zeroizing<String>,
    password: Zeroizing<String>,
}
impl Credentials {
    pub fn new(email: String, password: String) -> Result<Self> {
        let credentials = Self {
            email: Zeroizing::new(email),
            password: Zeroizing::new(password),
        };
        credentials.validate()?;
        Ok(credentials)
    }
    pub fn encode(&self) -> Result<Zeroizing<Vec<u8>>> {
        serde_json::to_vec(&(&*self.email, &*self.password))
            .map(Zeroizing::new)
            .map_err(|_| {
                Error::new(
                    "credentials",
                    "Could not prepare credentials for encryption.",
                )
            })
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let (email, password): (String, String) = serde_json::from_slice(bytes).map_err(|_| {
            Error::new(
                "credentials",
                "Saved credentials could not be read. Forget them and sign in again.",
            )
        })?;
        Self::new(email, password)
    }
    fn validate(&self) -> Result<()> {
        if self.email.is_empty()
            || self.email.len() > 1024
            || !self.email.contains('@')
            || self.password.is_empty()
            || self.password.len() > 2048
        {
            return Err(Error::new(
                "credentials",
                "Enter your e-Pack email address and password.",
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Default, Serialize)]
pub struct SessionStatus {
    pub authenticated: bool,
    pub verified_at: Option<u64>,
    pub saved_credentials: bool,
}
fn verified_status() -> SessionStatus {
    SessionStatus {
        authenticated: true,
        saved_credentials: false,
        verified_at: Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        ),
    }
}
pub struct Session {
    client: Client,
    status: SessionStatus,
    account_key: String,
}
fn transport_error(_: reqwest::Error) -> Error {
    Error::new(
        "auth_network",
        "e-Pack authentication connection failed. No automatic login retry was attempted.",
    )
}
fn auth_http(response: &Response) -> Result<()> {
    match response.status().as_u16() {
        200..=299 => Ok(()),
        401 => Err(Error::new(
            "session_expired",
            "e-Pack session expired or credentials were rejected. Sign in again.",
        )),
        403 => Err(Error::new(
            "access_denied",
            "e-Pack denied access. Complete any account checks on the site.",
        )),
        429 => Err(Error::new(
            "rate_limited",
            "e-Pack rate-limited authentication. Wait before trying again.",
        )),
        _ => Err(Error::new(
            "auth_http",
            "e-Pack authentication returned an unexpected HTTP status.",
        )),
    }
}
fn private_body(response: Response) -> Result<Zeroizing<String>> {
    let mut bytes = Zeroizing::new(Vec::new());
    response
        .take((MAX_BODY + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::new("auth_network", "Could not read authentication response."))?;
    if bytes.len() > MAX_BODY {
        return Err(Error::schema(
            "Authentication response exceeds the size limit.",
        ));
    }
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| Error::schema("Authentication response is not UTF-8."))?;
    Ok(Zeroizing::new(text.to_owned()))
}
fn requires_two_factor(value: &Value) -> Result<bool> {
    if !value["failure"].is_null() {
        return Err(Error::new(
            "authentication_failed",
            "e-Pack rejected sign-in. Check credentials or complete account checks on the site.",
        ));
    }
    value["success"]["Requires2FA"].as_bool().ok_or_else(|| {
        Error::schema("Login response changed; sign-in stopped without establishing a session.")
    })
}
fn redirect_url(current: &Url, location: &str) -> Result<Url> {
    let url = current
        .join(location)
        .map_err(|_| Error::schema("Invalid authentication redirect."))?;
    if url.scheme() != "https"
        || url.host_str() != Some("www.upperdeckepack.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Error::new("auth_redirect", "Authentication requires an unsupported redirect. No credentials were sent to that destination."));
    }
    Ok(url)
}
fn check_user_script(script: &str, expected_email: Option<&str>) -> Result<String> {
    if script.trim().is_empty() {
        return Err(Error::new(
            "session_expired",
            "No authenticated e-Pack account was returned.",
        ));
    }
    let (left, right) = script
        .split_once('=')
        .ok_or_else(|| Error::schema("Account response wrapper changed."))?;
    let left: String = left.chars().filter(|c| !c.is_whitespace()).collect();
    if left != "window[\"clientData\"]" && left != "window['clientData']" {
        return Err(Error::schema(
            "Account response wrapper changed; script was not executed.",
        ));
    }
    // Parse only the observed JSON assignment; never evaluate provider JS.
    let value: Value = serde_json::from_str(right.trim().trim_end_matches(';'))
        .map_err(|_| Error::schema("Account JSON changed; script was not executed."))?;
    let email = value["user"]["user"]["Email"]
        .as_str()
        .filter(|s| !s.is_empty());
    let username = value["user"]["user"]["Username"]
        .as_str()
        .filter(|s| !s.is_empty());
    if email.is_none()
        || username.is_none()
        || value["user"]["userFullyLoaded"] != true
        || !value["user"]["error"].is_null()
        || expected_email.is_some_and(|expected| {
            !email.is_some_and(|actual| actual.eq_ignore_ascii_case(expected))
        })
    {
        return Err(Error::new(
            "session_expired",
            "An authenticated account could not be verified. Sign in again.",
        ));
    }
    Ok(super::collection::account_key(username.unwrap()))
}
trait LoginTransport {
    fn identity(&mut self, credentials: &Credentials, code: &str) -> Result<bool>;
    fn establish(&mut self, credentials: &Credentials, code: &str) -> Result<()>;
    fn verify_account(&mut self, expected_email: Option<&str>) -> Result<()>;
}
fn login_flow(
    transport: &mut impl LoginTransport,
    credentials: &Credentials,
    mut prompt_code: impl FnMut() -> Result<Zeroizing<String>>,
) -> Result<()> {
    credentials.validate()?;
    let mut code = Zeroizing::new(String::new());
    if transport.identity(credentials, &code)? {
        code = prompt_code()?;
        if code.is_empty() || code.len() > 128 {
            return Err(Error::new(
                "two_factor",
                "A current two-factor code is required.",
            ));
        }
        if transport.identity(credentials, &code)? {
            return Err(Error::new(
                "two_factor",
                "Two-factor authentication was not completed. Sign-in stopped.",
            ));
        }
    }
    transport.establish(credentials, &code)?;
    transport.verify_account(Some(&credentials.email))
}
impl Session {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .https_only(true)
            .cookie_store(true)
            .redirect(Policy::none())
            .referer(false)
            .user_agent(concat!("HockeyCardCompanion/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(transport_error)?;
        Ok(Self {
            client,
            status: SessionStatus::default(),
            account_key: String::new(),
        })
    }
    pub fn login(
        &mut self,
        credentials: &Credentials,
        prompt_code: impl FnMut() -> Result<Zeroizing<String>>,
    ) -> Result<SessionStatus> {
        login_flow(self, credentials, prompt_code)?;
        self.status = verified_status();
        Ok(self.status.clone())
    }
    pub fn verify(&mut self) -> Result<SessionStatus> {
        self.status = SessionStatus::default();
        self.verify_account(None)?;
        self.status = verified_status();
        Ok(self.status.clone())
    }
    pub fn status(&self) -> SessionStatus {
        self.status.clone()
    }
    pub fn account_key(&self) -> Option<&str> {
        self.status
            .authenticated
            .then_some(self.account_key.as_str())
    }
    pub fn collection_page(&mut self, page: u32) -> Result<Value> {
        if !self.status.authenticated {
            return Err(Error::new(
                "session_expired",
                "Sign in to e-Pack before syncing your collection.",
            ));
        }
        let request = self
            .client
            .get(format!("{ROOT}/api/Collection/ViewCards"))
            .query(&[
                ("page", page.to_string()),
                ("filters", "o_u,tran".into()),
                ("mode", String::new()),
                ("search", String::new()),
                ("sort", String::new()),
            ])
            .header("Accept", "application/json");
        let trace = crate::diagnostics::Trace::begin(&request);
        let response = trace.send(request).map_err(transport_error)?;
        if matches!(response.status().as_u16(), 401 | 403) {
            self.status = SessionStatus::default();
        }
        super::collection::http_status(response.status().as_u16())?;
        if !response
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .is_some_and(|s| s.starts_with("application/json"))
        {
            return Err(Error::schema(
                "Collection response is not JSON. Sign in again or retry later.",
            ));
        }
        let body = private_body(response)?;
        let value = serde_json::from_str(&body)
            .map_err(|_| Error::schema("Collection response JSON changed."))?;
        trace.payload(crate::diagnostics::Payload::Collection, &value);
        Ok(value)
    }
    fn follow(&self, mut response: Response) -> Result<Response> {
        for _ in 0..5 {
            if !response.status().is_redirection() {
                return Ok(response);
            }
            if !matches!(response.status().as_u16(), 301..=303) {
                return Err(Error::new(
                    "auth_redirect",
                    "Unsupported authentication redirect method; no credentials were replayed.",
                ));
            }
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| Error::schema("Authentication redirect has no location."))?;
            let next = redirect_url(response.url(), location)?;
            response =
                crate::diagnostics::send_private(self.client.get(next)).map_err(transport_error)?;
        }
        if response.status().is_redirection() {
            return Err(Error::new(
                "auth_redirect",
                "Authentication redirect limit reached.",
            ));
        }
        Ok(response)
    }
}
impl LoginTransport for Session {
    fn identity(&mut self, credentials: &Credentials, code: &str) -> Result<bool> {
        let form = Form::new()
            .text("email", credentials.email.to_string())
            .text("password", credentials.password.to_string())
            .text("rememberMe", "")
            .text("twoFactorCode", code.to_owned())
            .text("site", STORE)
            .text("platform", "ePack");
        let response = crate::diagnostics::send_private(
            self.client
                .post(format!("{ROOT}{IDENTITY}"))
                .header("Origin", ROOT)
                .header("Accept", "application/json")
                .multipart(form),
        )
        .map_err(transport_error)?;
        auth_http(&response)?;
        if !response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|s| s.contains("application/json"))
        {
            return Err(Error::schema(
                "Identity response is not JSON; interactive site checks may be required.",
            ));
        }
        let body = private_body(response)?;
        let value = serde_json::from_str(&body)
            .map_err(|_| Error::schema("Identity response is invalid JSON."))?;
        requires_two_factor(&value)
    }
    fn establish(&mut self, credentials: &Credentials, code: &str) -> Result<()> {
        let fields = [
            ("email", credentials.email.as_str()),
            ("password", credentials.password.as_str()),
            ("rememberMe", ""),
            ("twoFactorCode", code),
            ("site", STORE),
            ("platform", "ePack"),
            ("returnPath", STORE),
        ];
        let response = crate::diagnostics::send_private(
            self.client
                .post(format!("{ROOT}{LOGIN}"))
                .header("Origin", ROOT)
                .form(&fields),
        )
        .map_err(transport_error)?;
        let response = self.follow(response)?;
        auth_http(&response)?;
        // The landing page is intentionally discarded without logging/parsing.
        Ok(())
    }
    fn verify_account(&mut self, expected_email: Option<&str>) -> Result<()> {
        let response = crate::diagnostics::send_private(
            self.client
                .get(format!("{ROOT}{USER_LOAD}"))
                .header("Cache-Control", "no-cache"),
        )
        .map_err(transport_error)?;
        auth_http(&response)?;
        let body = private_body(response)?;
        self.account_key = check_user_script(&body, expected_email)?;
        Ok(())
    }
}

#[cfg(windows)]
fn native_prompt(otp: bool) -> Result<Credentials> {
    use windows_sys::Win32::Security::Credentials::*;
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let title = wide(if otp {
        "Upper Deck e-Pack two-factor code"
    } else {
        "Sign in to Upper Deck e-Pack"
    });
    let message = wide(if otp {
        "Enter your current e-Pack two-factor code in the Password field. The code is not saved."
    } else {
        "Enter your e-Pack email in User name and your e-Pack password. Credentials are sent only to upperdeckepack.com and are not saved."
    });
    let target = wide("HockeyCardCompanion:upperdeckepack.com");
    let mut username = Zeroizing::new(vec![0u16; 1025]);
    let mut password = Zeroizing::new(vec![0u16; 2049]);
    if otp {
        let label = wide("Two-factor code");
        username[..label.len()].copy_from_slice(&label);
    }
    let info = CREDUI_INFOW {
        cbSize: std::mem::size_of::<CREDUI_INFOW>() as u32,
        pszCaptionText: title.as_ptr(),
        pszMessageText: message.as_ptr(),
        ..Default::default()
    };
    let flags = CREDUI_FLAGS_GENERIC_CREDENTIALS
        | CREDUI_FLAGS_DO_NOT_PERSIST
        | CREDUI_FLAGS_ALWAYS_SHOW_UI
        | CREDUI_FLAGS_EXCLUDE_CERTIFICATES
        | if otp { CREDUI_FLAGS_KEEP_USERNAME } else { 0 };
    // Windows owns the modal prompt. Buffers are bounded, remain alive for the
    // call and are zeroed on drop. No save checkbox/persistence is enabled.
    let result = unsafe {
        CredUIPromptForCredentialsW(
            &info,
            target.as_ptr(),
            std::ptr::null(),
            0,
            username.as_mut_ptr(),
            username.len() as u32,
            password.as_mut_ptr(),
            password.len() as u32,
            std::ptr::null_mut(),
            flags,
        )
    };
    if result == 1223 {
        return Err(Error::new("cancelled", "Sign-in cancelled."));
    }
    if result != 0 {
        return Err(Error::new(
            "credential_prompt",
            "Windows could not open the e-Pack credential prompt.",
        ));
    }
    let decode = |buffer: &[u16]| {
        String::from_utf16(&buffer[..buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len())])
            .map(Zeroizing::new)
            .map_err(|_| Error::new("credentials", "Credential text is invalid."))
    };
    Ok(Credentials {
        email: decode(&username)?,
        password: decode(&password)?,
    })
}
#[cfg(not(windows))]
fn native_prompt(_: bool) -> Result<Credentials> {
    Err(Error::new(
        "platform",
        "Native e-Pack sign-in requires Windows.",
    ))
}
#[cfg(test)]
pub fn prompt_credentials() -> Result<Credentials> {
    native_prompt(false)
}
pub fn prompt_code() -> Result<Zeroizing<String>> {
    let credentials = native_prompt(true)?;
    Ok(credentials.password)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn account_script_is_parsed_without_execution_or_account_exposure() {
        let value = json!({"user":{"user":{"Email":"fixture@example.invalid","Username":"fixture"},"userFullyLoaded":true,"error":null}});
        let script = format!("window['clientData'] = {value};");
        assert!(check_user_script(&script, Some("fixture@example.invalid")).is_ok());
        assert!(check_user_script(&script, Some("other@example.invalid")).is_err());
        assert!(check_user_script(&format!("{script}evil()"), None).is_err());
        assert!(check_user_script("window['clientData'] = {\"user\":null}", None).is_err());
        assert_eq!(
            check_user_script("", None).unwrap_err().code,
            "session_expired"
        );
        assert_eq!(
            serde_json::to_value(verified_status())
                .unwrap()
                .as_object()
                .unwrap()
                .len(),
            3
        );
    }
    #[test]
    fn identity_failures_and_challenges_are_distinct() {
        assert!(
            !requires_two_factor(&json!({"success":{"Requires2FA":false},"failure":null})).unwrap()
        );
        assert!(requires_two_factor(&json!({"success":{"Requires2FA":true}})).unwrap());
        assert!(
            requires_two_factor(&json!({"failure":"sensitive provider message"}))
                .unwrap_err()
                .to_string()
                .find("sensitive")
                .is_none()
        );
        assert!(requires_two_factor(&json!({"success":true})).is_err());
    }
    #[test]
    fn token_redirects_are_origin_bound() {
        let current = Url::parse(&format!("{ROOT}{LOGIN}")).unwrap();
        assert!(redirect_url(&current, "/Store/?token=synthetic").is_ok());
        for destination in [
            "https://evil.test/?token=synthetic",
            "http://www.upperdeckepack.com/",
            "https://www.upperdeckepack.com:444/",
            "https://user:pass@www.upperdeckepack.com/",
        ] {
            assert!(redirect_url(&current, destination).is_err());
        }
    }
    struct Fake {
        challenge: bool,
        calls: Vec<&'static str>,
        reject: bool,
    }
    impl LoginTransport for Fake {
        fn identity(&mut self, _: &Credentials, code: &str) -> Result<bool> {
            self.calls.push("identity");
            if self.reject {
                return Err(Error::new("authentication_failed", "Rejected."));
            }
            Ok(self.challenge && code.is_empty())
        }
        fn establish(&mut self, _: &Credentials, _: &str) -> Result<()> {
            self.calls.push("establish");
            Ok(())
        }
        fn verify_account(&mut self, _: Option<&str>) -> Result<()> {
            self.calls.push("verify");
            Ok(())
        }
    }
    #[test]
    fn challenges_complete_before_establish_and_rejection_is_not_retried() {
        let credentials = Credentials {
            email: Zeroizing::new("fixture@example.invalid".into()),
            password: Zeroizing::new("synthetic".into()),
        };
        let mut fake = Fake {
            challenge: true,
            calls: vec![],
            reject: false,
        };
        login_flow(&mut fake, &credentials, || {
            Ok(Zeroizing::new("123456".into()))
        })
        .unwrap();
        assert_eq!(
            fake.calls,
            vec!["identity", "identity", "establish", "verify"]
        );
        fake.calls.clear();
        fake.reject = true;
        assert!(login_flow(&mut fake, &credentials, || panic!("must not prompt")).is_err());
        assert_eq!(fake.calls, vec!["identity"]);
    }
    #[test]
    #[ignore = "Requires owner interaction with native Windows credential prompt; never CI"]
    fn live_native_authentication_observation() {
        let credentials =
            prompt_credentials().expect("Native credential entry cancelled or unavailable.");
        let mut session = Session::new().unwrap();
        let status = session
            .login(&credentials, prompt_code)
            .expect("Native sign-in verification failed.");
        assert!(status.authenticated);
        assert!(session.verify().unwrap().authenticated);
        println!("Native HTTPS account verification succeeded; no account fields were logged.");
    }
}
