//! Native COMC request pacing. The start interval caps fast consecutive steps.
use std::time::Duration;

const DEFAULT_DELAY_MS: u64 = 500;
const MIN_STEP_INTERVAL: Duration = Duration::from_millis(1_500);

pub(crate) fn delay_ms() -> u64 {
    std::env::var("OVERLAY_FORGE_COMC_SYNC_PACE_MS")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|delay| (50..=5_000).contains(delay))
        .unwrap_or(DEFAULT_DELAY_MS)
}

pub(crate) fn after_step(elapsed: Duration) -> Duration {
    Duration::from_millis(delay_ms()).max(MIN_STEP_INTERVAL.saturating_sub(elapsed))
}
