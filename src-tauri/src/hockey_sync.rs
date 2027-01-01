//! One bounded COMC sync step. The background job owns scheduling and retries.
use hockey_comc_inventory::{
    sync::{ComcSync, SalesSkipReason, SyncStep},
    InventoryError,
};

pub(crate) enum StepFailure {
    Transient {
        message: String,
        retry_after_ms: u64,
        sales_skip: Option<SalesSkipReason>,
    },
    Provider(String),
    Fatal(String),
}

impl StepFailure {
    pub(crate) fn message(&self) -> &str {
        match self {
            Self::Transient { message, .. } | Self::Provider(message) | Self::Fatal(message) => {
                message
            }
        }
    }

    pub(crate) fn retry_after_ms(&self) -> Option<u64> {
        match self {
            Self::Transient { retry_after_ms, .. } => Some(*retry_after_ms),
            Self::Provider(_) | Self::Fatal(_) => None,
        }
    }

    pub(crate) fn sales_skip(&self) -> Option<SalesSkipReason> {
        match self {
            Self::Transient { sales_skip, .. } => *sales_skip,
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    fn page(error: crate::windows::ComcPageError, context: Option<String>) -> Self {
        use crate::windows::ComcPageError;
        let with_context = |message: String| match &context {
            Some(context) => format!("{context}: {message}"),
            None => message,
        };
        match error {
            ComcPageError::NeedsSignIn => {
                Self::Fatal(with_context("Connect COMC, then resume the sync.".into()))
            }
            ComcPageError::ActionRequired(message) | ComcPageError::NeedsBrowserVerification(message) => {
                Self::Fatal(with_context(message))
            }
            ComcPageError::Unavailable(message) => Self::Provider(with_context(message)),
            ComcPageError::MissingCard { status, retry_after_ms } => Self::Transient {
                message: with_context(format!("COMC card page returned HTTP {status}.")),
                retry_after_ms,
                sales_skip: Some(if status == 410 { SalesSkipReason::Gone } else { SalesSkipReason::NotFound }),
            },
            ComcPageError::Transient { message, retry_after_ms, timeout } => Self::Transient {
                message: with_context(message),
                retry_after_ms,
                sales_skip: timeout.map(|_| SalesSkipReason::FetchTimedOut),
            },
        }
    }
}

impl From<InventoryError> for StepFailure {
    fn from(error: InventoryError) -> Self {
        match error {
            InventoryError::Busy => Self::Transient {
                message: "Saved COMC sync data is temporarily busy.".into(),
                retry_after_ms: 0,
                sales_skip: None,
            },
            InventoryError::Unavailable => {
                Self::Fatal("Saved COMC sync data could not be read or updated.".into())
            }
            InventoryError::Invalid(message) => Self::Fatal(message.into()),
        }
    }
}

impl From<String> for StepFailure {
    fn from(message: String) -> Self {
        Self::Fatal(message)
    }
}

impl From<&str> for StepFailure {
    fn from(message: &str) -> Self {
        Self::Fatal(message.into())
    }
}

#[derive(Clone, Copy)]
pub(crate) enum StepOutcome {
    Committed,
    Waiting,
    Finished,
}

pub(crate) fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(target_os = "linux")]
pub(crate) fn record_backoff(
    sync: &ComcSync<'_>,
    previous: Option<hockey_comc_inventory::sync::RateLimitBackoff>,
    retry_after_ms: u64,
    step_committed: Option<bool>,
) -> Result<(), StepFailure> {
    use hockey_comc_inventory::sync::RateLimitBackoff;
    let now = now_ms();
    let backoff = RateLimitBackoff::next(previous, now, retry_after_ms);
    if let Err(error) = sync.save_rate_limit(backoff) {
        crate::windows::ScanStepTrace::restore_rate_limit_ms(retry_after_ms);
        return Err(error.into());
    }
    eprintln!(
        "comc-rate-limit ts_ms={now} backoff_started attempt={} wait_ms={} retry_at_ms={} step_committed={step_committed:?}",
        backoff.attempt, backoff.retry_at_ms.saturating_sub(now), backoff.retry_at_ms
    );
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) fn run_step(
    app: &tauri::AppHandle,
    session: &str,
    sync: &ComcSync<'_>,
    work: SyncStep,
    start: bool,
) -> Result<StepOutcome, StepFailure> {
    use crate::{
        comc_pacing::Pacing, hockey_inventory::InventoryRefresh, profiles::ProfileService,
        windows::ScanStepTrace,
    };
    use hockey_comc_inventory::{
        activity::ActivityReason,
        market::MarketStore,
        sales::{PriceDeferralReason, SalesHistory, SalesObservation},
        sync::SalesCheck,
    };
    use std::{thread, time::Instant};
    use tauri::Manager;
    let inventory = app
        .try_state::<InventoryRefresh>()
        .ok_or("The COMC inventory store is unavailable.")?;
    let sales = app
        .try_state::<SalesHistory>()
        .ok_or("The COMC sales store is unavailable.")?;
    let state = app.state::<crate::AppState>();
    let authorize = || ProfileService::require_admin(&state, session);
    drop(authorize()?);
    // The SQLite checkpoint has already been advanced for a cached deferral.
    // No provider request or pacing delay is needed.
    if matches!(&work, SyncStep::DeferredSales { .. }) {
        return Ok(StepOutcome::Committed);
    }
    let prepared = Instant::now();
    let previous_backoff = sync.rate_limit()?;
    if let Some(delay) = ScanStepTrace::take_rate_limit_ms() {
        record_backoff(sync, previous_backoff, delay, None)?;
        return Ok(StepOutcome::Waiting);
    }
    if previous_backoff.is_some_and(|backoff| backoff.retry_at_ms > now_ms()) {
        return Ok(StepOutcome::Waiting);
    }
    let pacing = if matches!(&work, SyncStep::Sales { .. }) {
        Pacing::SalesCheck
    } else {
        Pacing::Standard
    };
    let finished = matches!(&work, SyncStep::Finished);
    let phase = match &work {
        SyncStep::Inventory => "inventory",
        SyncStep::Market { .. } | SyncStep::Search { .. } => "recently_added",
        SyncStep::MatchOwned(_) => "match_owned",
        SyncStep::MatchAuction { .. } => "match_auction",
        SyncStep::Sales { .. } => "recent_sales",
        SyncStep::DeferredSales { .. } => "deferred_sales",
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
        return Ok(StepOutcome::Waiting);
    }

    let result: Result<(), StepFailure> = (|| {
        if !finished {
            let browser = state.windows.open_comc_watch(app)?.with_scan_trace(&trace);
            match work {
                SyncStep::Inventory => {
                    let capture = browser
                        .read_inventory(true)
                        .map_err(|error| StepFailure::page(error, None))?;
                    let _profile = authorize()?;
                    let items = capture.owned_cards()?;
                    trace.log(format_args!("storage_started owned={}", items.len()));
                    inventory.store.save_complete_capture(capture)?;
                    sync.save_inventory(&items)?;
                }
                SyncStep::Market {
                    page: number,
                    filter,
                } => {
                    trace.log(format_args!("listing_page page={number}"));
                    let page = browser
                        .read_recently_added(number, filter)
                        .map_err(|error| StepFailure::page(error, None))?;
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
                            market.save_recently_added(capture.clone())?;
                        }
                    }
                    sync.save_market_page(number, page.market, page.next)?;
                }
                SyncStep::Search { branch_id, page: number, path, broad } => {
                    trace.log(format_args!("listing_page branch={branch_id} page={number}"));
                    let page = browser
                        .read_scoped_market(&path, number)
                        .map_err(|error| StepFailure::page(error, Some(format!("COMC search {path}, page {number}"))))?;
                    let _profile = authorize()?;
                    trace.log(format_args!(
                        "storage_started page={number} rows={} auctions={} next={}",
                        page.market.as_ref().map_or(0, |market| market.card_count()),
                        page.auctions.len(), page.next
                    ));
                    if broad && number == 1 {
                        if let (Some(market), Some(capture)) =
                            (app.try_state::<MarketStore>(), page.market.as_ref())
                        {
                            market.save_recently_added(capture.clone())?;
                        }
                    }
                    sync.save_search_page(branch_id, number, page.market, page.next, page.auctions)?;
                }
                SyncStep::MatchAuction { id, url } => {
                    let source = browser.resolve_auction_card(&url).map_err(|error| {
                        StepFailure::page(error, Some(format!("COMC auction catalogue ID {id}")))
                    })?;
                    let _profile = authorize()?;
                    trace.log(format_args!("storage_started auction_card_matched={}", source.is_some()));
                    sync.save_auction_match(&id, source.as_deref())?;
                }
                SyncStep::MatchOwned(item) => {
                    let source = browser.resolve_owned_card(&item).map_err(|error| {
                        StepFailure::page(error, Some(format!("Owned item {item}")))
                    })?;
                    let _profile = authorize()?;
                    trace.log(format_args!("storage_started matched={}", source.is_some()));
                    sync.save_match(&item, source.as_deref())?;
                }
                SyncStep::Sales { id, url, head, price_deferral_eligible, activity } => {
                    trace.log(format_args!("sales_checkpoint_started"));
                    let checkpoint = sales.sync_checkpoint(&url, head)?
                        .with_market_price_range(price_deferral_eligible)
                        .with_market_activity(activity);
                    trace.log(format_args!(
                        "sales_checkpoint_ready previous_page={} saved_overlap_rows={}",
                        checkpoint.has_previous_page(),
                        checkpoint.overlap_row_count()
                    ));
                    let data = browser
                        .refresh_recent_sales(&url, checkpoint)
                        .map_err(|error| {
                            StepFailure::page(error, Some(format!("COMC catalogue ID {id}")))
                        })?;
                    let _profile = authorize()?;
                    let no_sales = data.sales.is_empty()
                        && !data.unchanged
                        && !data.incremental
                        && !data.limited;
                    let decision = if let Some(reason) = data.price_deferral_reason.as_ref() {
                        match reason {
                            PriceDeferralReason::BelowMinimum => "below_one_dollar",
                            PriceDeferralReason::AboveMaximum => "above_250_dollars",
                        }
                    } else if let Some(reason) = data.activity_deferral_reason.as_ref() {
                        match reason {
                            ActivityReason::Inactive => "inactive_sales",
                            ActivityReason::NoRecordedSales => "no_recorded_sales",
                            ActivityReason::LowVolume => "low_sales_volume",
                        }
                    } else if data.unchanged {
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
                    let observation = if data.sales.is_empty() {
                        None
                    } else {
                        Some(SalesObservation {
                            source_url: url,
                            sales: data.sales,
                        })
                    };
                    sync.save_sales(
                        &id,
                        SalesCheck {
                            head: data.head,
                            unchanged: data.unchanged,
                            incremental: data.incremental,
                            no_sales,
                            observation,
                            limited: data.limited,
                            latest_sale: data.latest_sale,
                            price_deferral_reason: data.price_deferral_reason,
                            sales_activity: data.sales_activity,
                            activity_deferral_reason: data.activity_deferral_reason,
                        },
                    )?;
                }
                SyncStep::Finished | SyncStep::DeferredSales { .. } => {}
            }
            trace.log(format_args!("storage_committed"));
            let pace = pacing.after_step(step_started.elapsed());
            trace.log(format_args!("pacing_started wait_ms={}", pace.as_millis()));
            thread::sleep(pace);
        }
        Ok(())
    })();

    let success = if finished {
        StepOutcome::Finished
    } else {
        StepOutcome::Committed
    };
    let result = match (ScanStepTrace::take_rate_limit_ms(), result) {
        (Some(retry_after_ms), outcome) => {
            let retry_after_ms = outcome
                .as_ref()
                .err()
                .and_then(StepFailure::retry_after_ms)
                .map_or(retry_after_ms, |delay| delay.max(retry_after_ms));
            record_backoff(
                sync,
                previous_backoff,
                retry_after_ms,
                Some(outcome.is_ok()),
            )?;
            match outcome {
                Ok(()) => Ok(success),
                Err(StepFailure::Provider(_) | StepFailure::Transient { .. }) => {
                    Ok(StepOutcome::Waiting)
                }
                Err(failure @ StepFailure::Fatal(_)) => Err(failure),
            }
        }
        (None, Ok(())) => {
            if previous_backoff.is_some() {
                sync.clear_rate_limit()?;
                trace.log_rate_limit(format_args!("backoff_cleared"));
            }
            Ok(success)
        }
        (None, Err(failure)) => Err(failure),
    };
    match &result {
        Ok(_) => {
            if let Ok(status) = sync.progress() {
                trace.log(format_args!(
                    "step_finished next_phase={:?} listing_pages={} listing_baseline={} listing_gap={} sales_checked={} sales_pending={} sales_added={}",
                    status.phase, status.market_pages, status.market_baseline, status.market_gap,
                    status.sales_checked, status.sales_pending, status.sales_added,
                ));
            }
        }
        Err(_) => trace.log(format_args!("step_interrupted checkpoint_retained=true")),
    }
    result
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn run_step(
    _app: &tauri::AppHandle,
    _session: &str,
    _sync: &ComcSync<'_>,
    _work: SyncStep,
    _start: bool,
) -> Result<StepOutcome, StepFailure> {
    Err("Manual COMC sync is available on Ubuntu desktop.".into())
}
