//! Native COMC request pacing. The start interval caps fast consecutive steps.
use std::time::Duration;

const MIN_STEP_INTERVAL: Duration = Duration::from_millis(375);

#[derive(Clone, Copy)]
pub(crate) enum Pacing {
    Standard,
    SalesCheck,
}

impl Pacing {
    pub(crate) fn delay_ms(self) -> u64 {
        let default = match self {
            Self::Standard => 100,
            Self::SalesCheck => 50,
        };
        std::env::var("OVERLAY_FORGE_COMC_SYNC_PACE_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .filter(|delay| (50..=5_000).contains(delay))
            .unwrap_or(default)
    }

    pub(crate) fn after_step(self, elapsed: Duration) -> Duration {
        Duration::from_millis(self.delay_ms()).max(MIN_STEP_INTERVAL.saturating_sub(elapsed))
    }
}
