//! Metadata-only wire diagnostics for the app-owned COMC WebKit views.
use std::{
    collections::HashSet,
    fs,
    process::Command,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::Url;
use webkit2gtk::{
    glib::prelude::ObjectExt, LoadEvent, URIRequest, URIRequestExt, URIResponse, URIResponseExt,
    WebResourceExt, WebView, WebViewExt,
};

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
static LAST_TCP: Mutex<Option<Instant>> = Mutex::new(None);

pub(super) fn navigation(uri: &Url, allowed: bool) -> bool {
    if !allowed {
        eprintln!(
            "comc-wire !! navigation blocked by app policy: {}",
            endpoint(uri.as_str())
        );
    }
    allowed
}

pub(super) fn attach(view: &WebView) {
    view.connect_resource_load_started(|_, resource, _| {
        let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
        // The redirect response is nullable for the initial send. The generated
        // binding treats it as non-null, so read the signal through GLib values.
        resource.connect_local("sent-request", false, move |values| {
            if let (Ok(request), Ok(response)) = (
                values[1].get::<URIRequest>(),
                values[2].get::<Option<URIResponse>>(),
            ) {
                if let Some(response) = response {
                    inbound(id, &response);
                }
                outbound(id, &request);
            }
            None
        });
        resource.connect_response_notify(move |resource| {
            if let Some(response) = resource.response() {
                inbound(id, &response);
            }
        });
        resource.connect_failed(move |resource, error| {
            eprintln!(
                "comc-wire !! #{id} resource failed domain={:?} {}",
                error.domain(),
                endpoint(resource.uri().as_deref().unwrap_or_default())
            );
        });
    });
    view.connect_load_changed(|view, phase| {
        let uri = view.uri().unwrap_or_default();
        if !uri.starts_with("https://") {
            return;
        }
        match phase {
            LoadEvent::Committed => {
                if let Some((_, errors)) = view.tls_info() {
                    eprintln!(
                        "comc-wire TLS {} certificate flags={:#x}",
                        endpoint(&uri),
                        errors.bits()
                    );
                }
                tcp_snapshot();
            }
            LoadEvent::Finished => eprintln!("comc-wire == document finished {}", endpoint(&uri)),
            _ => {}
        }
    });
    view.connect_load_failed_with_tls_errors(|_, uri, _, errors| {
        eprintln!(
            "comc-wire TLS !! {} certificate flags={:#x}",
            endpoint(uri),
            errors.bits()
        );
        tcp_snapshot();
        false
    });
    view.connect_web_process_terminated(|_, reason| {
        eprintln!("comc-wire !! WebKit process terminated: {reason:?}");
    });
}

fn outbound(id: u64, request: &URIRequest) {
    let method = request.http_method().unwrap_or_default();
    let url = request.uri().unwrap_or_default();
    eprintln!("comc-wire >> #{id} {method} {}", endpoint(&url));
    if let Some(headers) = request.http_headers() {
        headers.foreach(|name, value| header(">>", id, name, value));
    }
}

fn inbound(id: u64, response: &URIResponse) {
    let url = response.uri().unwrap_or_default();
    eprintln!(
        "comc-wire << #{id} HTTP {} {}",
        response.status_code(),
        endpoint(&url)
    );
    if let Some(headers) = response.http_headers() {
        headers.foreach(|name, value| header("<<", id, name, value));
    }
}

fn header(direction: &str, id: u64, name: &str, value: &str) {
    let value = match name.to_ascii_lowercase().as_str() {
        "accept"
        | "accept-encoding"
        | "cache-control"
        | "cf-cache-status"
        | "cf-mitigated"
        | "cf-ray"
        | "connection"
        | "content-encoding"
        | "content-length"
        | "content-type"
        | "date"
        | "retry-after"
        | "server"
        | "sec-fetch-dest"
        | "sec-fetch-mode"
        | "sec-fetch-site"
        | "strict-transport-security"
        | "transfer-encoding" => value
            .chars()
            .filter(|c| !c.is_control())
            .take(512)
            .collect(),
        "location" | "origin" | "referer" => endpoint(value),
        _ => "[redacted]".into(),
    };
    eprintln!("comc-wire {direction} #{id} {name}: {value}");
}

fn endpoint(raw: &str) -> String {
    let Ok(url) = Url::parse(raw) else {
        return "[redacted target]".into();
    };
    if url.scheme() != "https" || url.host_str().is_none() {
        return "[non-HTTPS target]".into();
    }
    let path = match url.path() {
        path @ ("/" | "/Account/Login" | "/Manage/" | "/Manage/Inventory" | "/signin-oidc") => path,
        path if path.starts_with("/cdn-cgi/challenge-platform/") => {
            "/cdn-cgi/challenge-platform/[redacted]"
        }
        path if path.starts_with("/Cards/Hockey,sr") => "/Cards/Hockey,sr/[redacted]",
        path if path.starts_with("/Cards/Hockey/") => "/Cards/Hockey/[redacted]",
        path if path.ends_with("/oauth2/v2.0/authorize") => "/[redacted]/oauth2/v2.0/authorize",
        _ => "/[redacted]",
    };
    format!("{}{path}", url.origin().ascii_serialization())
}

fn tcp_snapshot() {
    let now = Instant::now();
    let Ok(mut last) = LAST_TCP.lock() else {
        return;
    };
    if last.is_some_and(|last| now.duration_since(last) < Duration::from_secs(10)) {
        return;
    }
    *last = Some(now);
    drop(last);
    let _ = std::thread::Builder::new()
        .name("comc-tcp-trace".into())
        .spawn(|| {
            let mut child_pids = HashSet::new();
            if let Ok(tasks) = fs::read_dir("/proc/self/task") {
                for task in tasks.flatten() {
                    if let Ok(children) = fs::read_to_string(task.path().join("children")) {
                        for pid in children
                            .split_whitespace()
                            .filter_map(|pid| pid.parse::<u32>().ok())
                        {
                            if fs::read_to_string(format!("/proc/{pid}/comm"))
                                .is_ok_and(|name| name.trim() == "WebKitNetworkPr")
                            {
                                child_pids.insert(pid);
                            }
                        }
                    }
                }
            }
            let Ok(output) = Command::new("/usr/bin/ss")
                .args(["-Htnpi", "( dport = :443 )"])
                .output()
            else {
                eprintln!("comc-wire TCP snapshot unavailable");
                return;
            };
            let mut count = 0;
            let mut selected = false;
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if line.starts_with(char::is_whitespace) {
                    if selected {
                        eprintln!("comc-wire TCP {}", line.trim());
                    }
                    continue;
                }
                selected = child_pids
                    .iter()
                    .any(|pid| line.contains(&format!("pid={pid},")));
                if selected {
                    count += 1;
                    eprintln!("comc-wire TCP {line}");
                }
            }
            eprintln!(
                "comc-wire TCP snapshot: {count} HTTPS sockets in this app's WebKit processes"
            );
        });
}
