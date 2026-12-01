use crate::{
    error::ApiError,
    hockey_inventory::{api_error, authorized_input},
    security::random_token,
    Shared,
};
use axum::{
    extract::{Request, State},
    http::StatusCode,
    Json,
};
use hockey_comc_inventory::research::{ResearchPage, ResearchQuery, ResearchScan};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Default)]
pub struct ResearchJob(Mutex<Option<Progress>>);

impl ResearchJob {
    fn update<T>(&self, id: &str, change: impl FnOnce(&mut Progress) -> T) -> Option<T> {
        self.0
            .lock()
            .ok()?
            .as_mut()
            .filter(|job| job.id == id)
            .map(change)
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    id: String,
    phase: Phase,
    checked: usize,
    lookups: usize,
    page: ResearchPage,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    Running,
    Cancelling,
    Cancelled,
    Complete,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Poll {
    id: String,
    cancel: bool,
}

pub async fn start(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<Progress>, ApiError> {
    let query = authorized_input::<ResearchQuery>(&state, request).await?;
    let permit = state
        .workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable())?;
    let scan =
        ResearchScan::plan(query, state.hockey_market.snapshot.as_ref()).map_err(api_error)?;
    let progress = Progress {
        id: random_token(),
        phase: Phase::Running,
        checked: 0,
        lookups: 0,
        page: scan.page.clone(),
    };
    {
        let mut active = state
            .hockey_research
            .0
            .lock()
            .map_err(|_| ApiError::unavailable())?;
        if active
            .as_ref()
            .is_some_and(|job| matches!(job.phase, Phase::Running | Phase::Cancelling))
        {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "A COMC research scan is already running.",
            ));
        }
        *active = Some(progress.clone());
    }

    let id = progress.id.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        run(&state, &id, scan);
    });
    Ok(Json(progress))
}

pub async fn poll(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<Progress>, ApiError> {
    let input = authorized_input::<Poll>(&state, request).await?;
    let mut active = state
        .hockey_research
        .0
        .lock()
        .map_err(|_| ApiError::unavailable())?;
    let job = active
        .as_mut()
        .filter(|job| job.id == input.id)
        .ok_or(ApiError(
            StatusCode::NOT_FOUND,
            "This COMC research scan is no longer available.",
        ))?;
    if input.cancel && job.phase == Phase::Running {
        job.phase = Phase::Cancelling;
    }
    Ok(Json(job.clone()))
}

fn run(state: &Shared, id: &str, mut scan: ResearchScan) {
    let cache = state.config.data_dir.join("comc-research-fixture.sqlite3");
    let history = state.hockey_market.sales.as_ref();
    for index in 0..scan.page.rows.len() {
        if !state
            .hockey_research
            .update(id, |job| job.phase == Phase::Running)
            .unwrap_or(false)
        {
            break;
        }
        let (result, attempted) = scan.collect(index, history, &cache);
        state.hockey_research.update(id, move |job| {
            job.checked += 1;
            job.lookups += usize::from(attempted);
            job.page.rows[index].result = result;
        });
    }

    state.hockey_research.update(id, |job| {
        job.phase = if job.phase == Phase::Cancelling {
            Phase::Cancelled
        } else {
            Phase::Complete
        };
    });
}
