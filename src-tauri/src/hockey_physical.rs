//! Native and browser control for an on-demand physical-card price scan.
use hockey_comc_inventory::{
    catalog_index::CatalogIndex,
    physical::{PhysicalInventory, Request},
};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewWindow};

#[cfg(target_os = "linux")]
use crate::{
    comc_pacing::Pacing,
    hockey_sync::{now_ms, record_backoff},
    hockey_sync_job::HockeySyncJob,
    profiles::ProfileService,
    windows::ScanStepTrace,
    AppState,
};
#[cfg(target_os = "linux")]
use hockey_comc_inventory::{
    sales::{LatestSale, SalesReadCheckpoint},
    sync::ComcSync,
};

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceStatus {
    running: bool,
    checked: usize,
    total: usize,
    error: Option<String>,
}

#[derive(Default)]
pub(crate) struct PhysicalPriceJob(Mutex<PriceStatus>);

#[tauri::command]
pub async fn hockey_physical(
    window: WebviewWindow,
    session_id: String,
    request: Request,
) -> Result<serde_json::Value, String> {
    crate::hockey_inventory::query_saved(window, session_id, move |app| {
        let catalog = app
            .try_state::<CatalogIndex>()
            .ok_or("The hockey catalogue is unavailable.")?;
        PhysicalInventory(&catalog)
            .execute(request)
            .map_err(|error| error.to_string())
    })
    .await
}

#[tauri::command]
pub async fn hockey_physical_prices_status(
    window: WebviewWindow,
    session_id: String,
) -> Result<PriceStatus, String> {
    crate::hockey_inventory::query_saved(window, session_id, status).await
}

#[tauri::command]
pub async fn hockey_physical_prices_start(
    window: WebviewWindow,
    session_id: String,
) -> Result<PriceStatus, String> {
    let session = session_id.clone();
    crate::hockey_inventory::query_saved(window, session_id, move |app| start(app, session)).await
}

pub(crate) fn status(app: &AppHandle) -> Result<PriceStatus, String> {
    app.state::<PhysicalPriceJob>()
        .0
        .lock()
        .map(|status| status.clone())
        .map_err(|_| "Physical Inventory pricing is unavailable.".into())
}

pub(crate) fn start(app: &AppHandle, session: String) -> Result<PriceStatus, String> {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, session);
        Err("COMC price scanning is available on Ubuntu desktop.".into())
    }
    #[cfg(target_os = "linux")]
    {
        let catalog = app
            .try_state::<CatalogIndex>()
            .ok_or("The hockey catalogue is unavailable.")?;
        let targets = PhysicalInventory(&catalog)
            .price_targets()
            .map_err(|error| error.to_string())?;
        let job = app.state::<PhysicalPriceJob>();
        let mut status = job
            .0
            .lock()
            .map_err(|_| "Physical Inventory pricing is unavailable.")?;
        if status.running {
            return Ok(status.clone());
        }
        let total = targets.len();
        if total == 0 {
            return Err("Add a physical card before scanning prices.".into());
        }
        let handle = app.clone();
        *status = PriceStatus {
            running: true,
            total,
            ..PriceStatus::default()
        };
        if std::thread::Builder::new()
            .name("hockey-physical-pricing".into())
            .spawn(move || {
                let result = scan(&handle, &session, targets);
                if let Ok(mut status) = handle.state::<PhysicalPriceJob>().0.lock() {
                    status.running = false;
                    status.error = result.err();
                }
            })
            .is_err()
        {
            *status = PriceStatus::default();
            return Err("Could not start the Physical Inventory price scan.".into());
        }
        Ok(status.clone())
    }
}

#[cfg(target_os = "linux")]
fn scan(app: &AppHandle, session: &str, targets: Vec<(String, String)>) -> Result<(), String> {
    let catalog = app.state::<CatalogIndex>();
    let physical = PhysicalInventory(&catalog);
    let sync = ComcSync(&catalog);
    let job = app.state::<HockeySyncJob>();
    let _guard = job.reserve_sales_probe()?;
    sync.initialize().map_err(|error| error.to_string())?;
    let state = app.state::<AppState>();
    for (id, url) in targets {
        drop(ProfileService::require_admin(&state, session)?);
        let previous = sync.rate_limit().map_err(|error| error.to_string())?;
        let cooldown =
            "COMC is rate limited. Wait for the cooldown, then click Scan COMC Prices again.";
        if let Some(delay) = ScanStepTrace::take_rate_limit_ms() {
            record_backoff(&sync, previous, delay, None)
                .map_err(|error| error.message().to_owned())?;
            return Err(cooldown.into());
        }
        if previous.is_some_and(|backoff| backoff.retry_at_ms > now_ms()) {
            return Err(cooldown.into());
        }
        let browser = state.windows.open_comc_watch(app)?;
        let started = std::time::Instant::now();
        let capture = browser.refresh_recent_sales(&url, SalesReadCheckpoint::default());
        if let Some(delay) = ScanStepTrace::take_rate_limit_ms() {
            record_backoff(&sync, previous, delay, None)
                .map_err(|error| error.message().to_owned())?;
            return Err(cooldown.into());
        }
        let capture = capture.map_err(|error| {
            error.into_message("Use Connect COMC to sign in, then click Scan COMC Prices again.")
        })?;
        if capture.pages == 0 && capture.limited {
            return Err(
                "COMC did not return readable Recent Sales. Click Scan COMC Prices to retry."
                    .into(),
            );
        }
        drop(ProfileService::require_admin(&state, session)?);
        let sale = capture
            .latest_sale
            .or_else(|| LatestSale::newest_observed_raw(&capture.sales));
        physical
            .save_price(&id, sale.as_ref())
            .map_err(|error| error.to_string())?;
        app.state::<PhysicalPriceJob>()
            .0
            .lock()
            .map_err(|_| "Physical Inventory pricing is unavailable.")?
            .checked += 1;
        std::thread::sleep(Pacing::SalesCheck.after_step(started.elapsed()));
    }
    Ok(())
}
