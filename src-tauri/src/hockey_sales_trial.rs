//! Opt-in local comparison of one Recent Sales read against the existing navigator.
use crate::{
    comc_pacing::Pacing,
    hockey_sync::{now_ms, record_backoff},
    hockey_sync_job,
    profiles::ProfileService,
    windows::ScanStepTrace,
    AppState,
};
use hockey_comc_inventory::{
    catalog_index::CatalogIndex,
    sales::{CardReference, SalesHistory},
    sync::ComcSync,
};
use serde_json::{json, Value};
use std::{thread, time::Instant};
use tauri::{AppHandle, Manager};

pub(crate) fn probe(
    app: &AppHandle,
    session: &str,
    source: &str,
    fetch: bool,
) -> Result<Value, String> {
    if !std::env::var_os("OVERLAY_FORGE_COMC_SALES_TRIAL").is_some_and(|value| value == "1") {
        return Err("The local Recent Sales trial is disabled.".into());
    }
    CardReference::from_market_url(source).map_err(|error| error.to_string())?;
    hockey_sync_job::ensure_idle_for_connection_reset(app, session)?;
    let state = app.state::<AppState>();
    drop(ProfileService::require_admin(&state, session)?);
    let catalog = app
        .try_state::<CatalogIndex>()
        .ok_or("The COMC sales database is unavailable.")?;
    let sales = app
        .try_state::<SalesHistory>()
        .ok_or("The COMC sales history is unavailable.")?;
    let job = app.state::<hockey_sync_job::HockeySyncJob>();
    let _probe = job.reserve_sales_probe()?;
    let sync = ComcSync(&catalog);
    let cooldown = sync.rate_limit().map_err(|error| error.to_string())?;
    if let Some(delay) = ScanStepTrace::take_rate_limit_ms() {
        record_backoff(&sync, cooldown, delay, None).map_err(|error| error.message().to_owned())?;
        return Err(
            "COMC rate-limited a preceding browser request. The trial is on cooldown.".into(),
        );
    }
    if cooldown.is_some_and(|value| value.retry_at_ms > now_ms()) {
        return Err("Wait for the saved COMC rate-limit cooldown before retrying.".into());
    }
    let checkpoint = sales
        .sync_checkpoint(source, None)
        .map_err(|error| error.to_string())?;
    let phase = if fetch {
        "sales_trial_fetch"
    } else {
        "sales_trial_navigation"
    };
    let trace = ScanStepTrace::begin(phase, || None);
    let browser = state.windows.open_comc_watch(app)?.with_scan_trace(&trace);
    let started = Instant::now();
    let response = browser.probe_recent_sales(source, checkpoint, fetch);
    let elapsed_ms = started.elapsed().as_millis();
    thread::sleep(Pacing::SalesCheck.after_step(started.elapsed()));
    trace.log(format_args!("trial_finished read_ms={elapsed_ms}"));
    if let Some(delay) = ScanStepTrace::take_rate_limit_ms() {
        record_backoff(&sync, cooldown, delay, None).map_err(|error| error.message().to_owned())?;
        return Err("COMC rate-limited a browser request. The trial is on cooldown.".into());
    }
    let capture =
        response.map_err(|error| error.into_message("Sign in to COMC before retrying."))?;
    Ok(json!({
        "elapsedMs": elapsed_ms,
        "pages": capture.pages,
        "rows": capture.sales,
        "limited": capture.limited
    }))
}
