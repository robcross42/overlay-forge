use crate::profiles::ProfileService;
use hockey_comc_inventory::{
    catalog_index::CatalogIndex,
    sync::{ComcSync, SalesScope, SyncProgress},
};
use tauri::{Manager, WebviewWindow};

#[tauri::command]
pub async fn hockey_sync_status(
    window: WebviewWindow,
    session_id: String,
) -> Result<SyncProgress, String> {
    sync(window, session_id, None).await
}

#[tauri::command]
pub async fn hockey_sync_step(
    window: WebviewWindow,
    session_id: String,
    start: bool,
    sales_scope: Option<SalesScope>,
) -> Result<SyncProgress, String> {
    sync(window, session_id, Some((start, sales_scope.unwrap_or_default()))).await
}

async fn sync(
    window: WebviewWindow,
    session_id: String,
    step: Option<(bool, SalesScope)>,
) -> Result<SyncProgress, String> {
    if window.label() != "main" {
        return Err("COMC sync is available in the main app only.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<crate::AppState>();
        drop(ProfileService::require_admin(&state, &session_id)?);
        let catalog = app
            .try_state::<CatalogIndex>()
            .ok_or("The COMC sales database is unavailable.")?;
        let sync = ComcSync(&catalog);
        if let Some((start, scope)) = step {
            return run_step(&app, &session_id, &sync, start, scope);
        }
        sync.initialize().map_err(storage_error)?;
        sync.progress().map_err(storage_error)
    })
    .await
    .map_err(|_| "COMC sync was interrupted.".to_owned())?
}

fn storage_error(error: hockey_comc_inventory::InventoryError) -> String {
    use hockey_comc_inventory::InventoryError;
    match error {
        InventoryError::Unavailable => "Saved COMC sync data could not be read or updated.".into(),
        InventoryError::Invalid(message) => message.into(),
    }
}

#[cfg(target_os = "linux")]
enum StepFailure {
    Provider(String),
    Other(String),
}

#[cfg(target_os = "linux")]
impl From<String> for StepFailure {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

#[cfg(target_os = "linux")]
impl StepFailure {
    fn page(error: crate::windows::ComcPageError, context: Option<String>) -> Self {
        use crate::windows::ComcPageError;
        let (message, recoverable) = match error {
            ComcPageError::NeedsSignIn => ("Connect COMC, then resume the sync.".into(), false),
            ComcPageError::Unavailable(message) => (message, true),
        };
        let message = match context {
            Some(context) => format!("{context}: {message}"),
            None => message,
        };
        if recoverable { Self::Provider(message) } else { Self::Other(message) }
    }
}

#[cfg(target_os = "linux")]
fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

#[cfg(target_os = "linux")]
fn record_backoff(
    sync: &ComcSync<'_>,
    previous: Option<hockey_comc_inventory::sync::RateLimitBackoff>,
    retry_after_ms: u64,
    step_committed: Option<bool>,
) -> Result<(), String> {
    use hockey_comc_inventory::sync::RateLimitBackoff;
    let now = now_ms();
    let backoff = RateLimitBackoff::next(previous, now, retry_after_ms);
    sync.save_rate_limit(backoff).map_err(storage_error)?;
    eprintln!(
        "comc-rate-limit ts_ms={now} backoff_started attempt={} wait_ms={} retry_at_ms={} step_committed={step_committed:?}",
        backoff.attempt, backoff.retry_at_ms.saturating_sub(now), backoff.retry_at_ms
    );
    Ok(())
}

#[cfg(target_os = "linux")]
fn run_step(
    app: &tauri::AppHandle,
    session: &str,
    sync: &ComcSync<'_>,
    start: bool,
    scope: SalesScope,
) -> Result<SyncProgress, String> {
    use crate::{
        hockey_inventory::InventoryRefresh,
        windows::ScanStepTrace,
    };
    use hockey_comc_inventory::{
        market::MarketStore,
        sales::{SalesHistory, SalesObservation},
        sync::{SalesCheck, SyncStep},
    };
    use std::{
        sync::Mutex,
        thread,
        time::Instant,
    };

    static STEP: Mutex<()> = Mutex::new(());
    let _step = STEP
        .try_lock()
        .map_err(|_| "A COMC sync step is already running.")?;
    let inventory = app
        .try_state::<InventoryRefresh>()
        .ok_or("The COMC inventory store is unavailable.")?;
    let sales = app
        .try_state::<SalesHistory>()
        .ok_or("The COMC sales store is unavailable.")?;
    let state = app.state::<crate::AppState>();
    let authorize = || ProfileService::require_admin(&state, session);
    let prepared = Instant::now();
    sync.initialize().map_err(storage_error)?;
    if start {
        sync.start_or_resume(scope).map_err(storage_error)?;
    }
    let previous_backoff = sync.rate_limit().map_err(storage_error)?;
    if let Some(delay) = ScanStepTrace::take_rate_limit_ms() {
        record_backoff(sync, previous_backoff, delay, None)?;
        return sync.progress().map_err(storage_error);
    }
    if previous_backoff.is_some_and(|backoff| backoff.retry_at_ms > now_ms()) {
        return sync.progress().map_err(storage_error);
    }
    let work = sync.next().map_err(storage_error)?;
    let phase = match &work {
        SyncStep::Inventory => "inventory",
        SyncStep::Market { .. } => "recently_added",
        SyncStep::MatchOwned(_) => "match_owned",
        SyncStep::Sales { .. } => "recent_sales",
        SyncStep::Finished => "finished",
    };
    let step_started = Instant::now();
    let trace = ScanStepTrace::begin(phase, || {
        sync.progress().ok().map(|status| status.started_at)
    });
    trace.log(format_args!(
        "queue_step_selected elapsed_ms={} start_or_resume={start}",
        prepared.elapsed().as_millis()
    ));

    if let Some(backoff) = previous_backoff {
        trace.log_rate_limit(format_args!("backoff_resume attempt={}", backoff.attempt));
    }

    if let Some(delay) = ScanStepTrace::take_rate_limit_ms() {
        record_backoff(sync, previous_backoff, delay, None)?;
        return sync.progress().map_err(storage_error);
    }

    let result: Result<(), StepFailure> = (|| {
        if !matches!(work, SyncStep::Finished) {
            let browser = state.windows.open_comc_watch(app)?.with_scan_trace(&trace);
            match work {
                SyncStep::Inventory => {
                    let capture = browser.read_inventory(true).map_err(|error| StepFailure::page(error, None))?;
                    let _profile = authorize()?;
                    let items = capture.owned_cards().map_err(storage_error)?;
                    trace.log(format_args!("storage_started owned={}", items.len()));
                    inventory
                        .store
                        .save_complete_capture(capture)
                        .map_err(storage_error)?;
                    sync.save_inventory(&items).map_err(storage_error)?;
                }
                SyncStep::Market { page: number, filter } => {
                    trace.log(format_args!("listing_page page={number}"));
                    let page = browser.read_recently_added(number, filter).map_err(|error| StepFailure::page(error, None))?;
                    let _profile = authorize()?;
                    trace.log(format_args!(
                        "storage_started page={number} rows={} next={}",
                        page.market.as_ref().map_or(0, |market| market.card_count()),
                        page.next
                    ));
                    if number == 1 {
                        if let (Some(market), Some(capture)) =
                            (app.try_state::<MarketStore>(), page.market.as_ref())
                        {
                            market
                                .save_recently_added(capture.clone())
                                .map_err(storage_error)?;
                        }
                    }
                    sync.save_market_page(number, page.market, page.next)
                        .map_err(storage_error)?;
                }
                SyncStep::MatchOwned(item) => {
                    let source = browser
                        .resolve_owned_card(&item)
                        .map_err(|error| StepFailure::page(error, Some(format!("Owned item {item}"))))?;
                    let _profile = authorize()?;
                    trace.log(format_args!("storage_started matched={}", source.is_some()));
                    sync.save_match(&item, source.as_deref())
                        .map_err(storage_error)?;
                }
                SyncStep::Sales { id, url, head } => {
                    trace.log(format_args!("sales_checkpoint_started"));
                    let checkpoint = sales.sync_checkpoint(&url, head).map_err(storage_error)?;
                    trace.log(format_args!(
                        "sales_checkpoint_ready previous_page={} saved_overlap_rows={}",
                        checkpoint.has_previous_page(),
                        checkpoint.overlap_row_count()
                    ));
                    let data = browser
                        .refresh_recent_sales(&url, Some(checkpoint))
                        .map_err(|error| {
                            StepFailure::page(error, Some(format!("COMC catalogue ID {id}")))
                        })?;
                    let _profile = authorize()?;
                    let no_sales = data.sales.is_empty()
                        && !data.unchanged
                        && !data.incremental
                        && !data.limited;
                    let decision = if data.unchanged {
                        "first_page_unchanged"
                    } else if data.incremental {
                        "verified_overlap"
                    } else if data.limited {
                        "page_limit"
                    } else if no_sales {
                        "no_sales"
                    } else {
                        "full_read"
                    };
                    trace.log(format_args!(
                        "storage_started decision={decision} pages={} rows={}",
                        data.pages,
                        data.sales.len()
                    ));
                    let added = if data.sales.is_empty() {
                        0
                    } else {
                        sales
                            .save(SalesObservation {
                                source_url: url,
                                sales: data.sales,
                            })
                            .map_err(storage_error)?
                            .added
                    };
                    let unchanged = data.unchanged || (data.incremental && added == 0);
                    sync.save_sales(
                        &id,
                        SalesCheck {
                            head: data.head,
                            unchanged,
                            no_sales,
                            added,
                            limited: data.limited,
                        },
                    )
                    .map_err(storage_error)?;
                }
                SyncStep::Finished => {}
            }
            trace.log(format_args!("storage_committed"));
            let pace = crate::comc_pacing::after_step(step_started.elapsed());
            trace.log(format_args!("pacing_started wait_ms={}", pace.as_millis()));
            thread::sleep(pace);
        }
        Ok(())
    })();

    let result = match (ScanStepTrace::take_rate_limit_ms(), result) {
        (Some(retry_after_ms), outcome) => {
            record_backoff(sync, previous_backoff, retry_after_ms, Some(outcome.is_ok()))?;
            match outcome {
                Ok(()) | Err(StepFailure::Provider(_)) => sync.progress().map_err(storage_error),
                Err(StepFailure::Other(message)) => Err(message),
            }
        }
        (None, Ok(())) => {
            if previous_backoff.is_some() {
                sync.clear_rate_limit().map_err(storage_error)?;
                trace.log_rate_limit(format_args!("backoff_cleared"));
            }
            sync.progress().map_err(storage_error)
        }
        (None, Err(StepFailure::Provider(message) | StepFailure::Other(message))) => Err(message),
    };
    match &result {
        Ok(status) => trace.log(format_args!(
            "step_finished next_phase={:?} listing_pages={} listing_baseline={} listing_gap={} sales_checked={} sales_pending={} sales_added={}",
            status.phase, status.market_pages, status.market_baseline, status.market_gap,
            status.sales_checked, status.sales_pending, status.sales_added,
        )),
        Err(_) => trace.log(format_args!("step_interrupted checkpoint_retained=true")),
    }
    result
}

#[cfg(not(target_os = "linux"))]
fn run_step(
    _app: &tauri::AppHandle,
    _session: &str,
    _sync: &ComcSync<'_>,
    _start: bool,
    _scope: SalesScope,
) -> Result<SyncProgress, String> {
    Err("Manual COMC sync is available on Ubuntu desktop.".into())
}
