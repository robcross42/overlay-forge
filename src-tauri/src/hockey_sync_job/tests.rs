//! Drive the real worker loop against a temporary SQLite catalogue and synthetic source.
use super::*;
use crate::windows::ComcPageError;
use hockey_comc_inventory::sync::RateLimitBackoff;

struct Fixture {
    path: std::path::PathBuf,
    index: CatalogIndex,
}

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("comc-test-{}.sqlite3", uuid::Uuid::new_v4()));
        std::fs::File::create_new(&path).unwrap();
        let index = CatalogIndex::new(path.clone());
        let sync = ComcSync(&index);
        sync.initialize().unwrap();
        sync.start_job(SalesScope::MarketOnly, ScanOptions::default(), 0)
            .unwrap();
        Self { path, index }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn drive(
    sync: &ComcSync<'_>,
    execute: impl FnMut(SyncStep, bool) -> Result<StepOutcome, StepFailure>,
) -> JobSummary {
    let job = HockeySyncJob::default();
    let attempts = supervise(&job, sync, || Ok(()), execute, || 253_402_300_799_999);
    assert_eq!(attempts, 0);
    assert!(!sync.job_state().unwrap().active);
    let summary = sync.job_summary(false).unwrap();
    assert_eq!(summary.model_invocations, 0);
    summary
}

#[test]
fn restart_uses_saved_checkpoint_and_completion_is_idempotent() {
    let f = Fixture::new();
    let sync = ComcSync(&f.index);
    let SyncStep::Search {
        branch_id, page, ..
    } = sync.next().unwrap()
    else {
        panic!()
    };
    sync.save_search_page(branch_id, page, None, true, vec![])
        .unwrap();
    let reopened = CatalogIndex::new(f.path.clone());
    let resumed = ComcSync(&reopened);
    resumed.initialize().unwrap();
    assert_eq!(resumed.job_summary(false).unwrap().state, "queued");
    let summary = drive(&resumed, |step, _| match step {
        SyncStep::Search {
            branch_id, page, ..
        } => {
            assert_eq!(page, 2);
            resumed.save_search_page(branch_id, page, None, false, vec![])?;
            Ok(StepOutcome::Committed)
        }
        SyncStep::Finished => Ok(StepOutcome::Finished),
        _ => panic!("unexpected provider work"),
    });
    assert_eq!(summary.state, "completed");
    assert!(summary.last_success_at.is_some());
    sync.finish_job().unwrap();
    assert_eq!(
        summary.events.len(),
        sync.job_summary(false).unwrap().events.len()
    );
    sync.start_job(SalesScope::Regular, ScanOptions::default(), 0)
        .unwrap();
    let next = sync.job_summary(false).unwrap();
    assert_eq!(next.run_id, summary.run_id + 1);
    assert_eq!(next.last_success_at, summary.last_success_at);
}

#[test]
fn pause_survives_reopen_and_cancel_requires_pause() {
    let f = Fixture::new();
    let sync = ComcSync(&f.index);
    let job = HockeySyncJob::default();
    assert!(job.end(&sync).is_err());
    job.stop(&sync).map_err(message).unwrap();
    sync.initialize().unwrap();
    let paused = drive(&sync, |_, _| panic!("paused work ran"));
    assert_eq!(paused.state, "paused");
    assert_eq!(paused.category.as_deref(), Some("user"));
    sync.start_job(SalesScope::MarketOnly, ScanOptions::default(), 0)
        .unwrap();
    assert_eq!(sync.job_summary(false).unwrap().run_id, paused.run_id);
    job.stop(&sync).map_err(message).unwrap();
    job.end(&sync).map_err(message).unwrap();
    let cancelled = drive(&sync, |_, _| panic!("cancelled work ran"));
    assert_eq!(cancelled.state, "cancelled");
    assert!(cancelled.last_success_at.is_none());
}

#[test]
fn retries_and_rate_limits_are_bounded() {
    let f = Fixture::new();
    let sync = ComcSync(&f.index);
    let mut calls = 0;
    let summary = drive(&sync, |_, _| {
        calls += 1;
        Err(StepFailure::Transient {
            message: "source busy".into(),
            retry_after_ms: 0,
            sales_skip: None,
        })
    });
    assert_eq!((calls, summary.retries), (4, 3));
    assert_eq!(summary.category.as_deref(), Some("transient"));
    sync.start_job(SalesScope::MarketOnly, ScanOptions::default(), 0)
        .unwrap();
    let summary = drive(&sync, |_, _| {
        sync.save_rate_limit(RateLimitBackoff::next(sync.rate_limit()?, 0, 90000))?;
        Ok(StepOutcome::Waiting)
    });
    assert_eq!(summary.category.as_deref(), Some("rateLimit"));
    assert_eq!(summary.blocked, 4);
    assert_eq!(sync.rate_limit().unwrap().unwrap().retry_at_ms, 90000);
}

#[test]
fn human_review_errors_never_retry_or_invoke_models() {
    for (failure, category, state) in [
        (
            StepFailure::page(ComcPageError::NeedsSignIn, None),
            "authentication",
            "paused",
        ),
        (
            StepFailure::page(
                ComcPageError::NeedsBrowserVerification("untrusted".into()),
                None,
            ),
            "verification",
            "paused",
        ),
        (
            StepFailure::page(ComcPageError::Unavailable("untrusted".into()), None),
            "missingData",
            "paused",
        ),
        (
            StepFailure::Fatal("synthetic failure".into()),
            "fatal",
            "failed",
        ),
    ] {
        let f = Fixture::new();
        let sync = ComcSync(&f.index);
        let mut failure = Some(failure);
        let summary = drive(&sync, |_, _| Err(failure.take().expect("unexpected retry")));
        assert_eq!(summary.state, state);
        assert_eq!(summary.category.as_deref(), Some(category));
        assert_eq!(summary.retries, 0);
        assert!(!sync
            .job_state()
            .unwrap()
            .message
            .unwrap()
            .contains("untrusted"));
    }
}

#[test]
fn model_guard_blocks_dispatch_and_releases_pooled_thread() {
    assert!(allow_model_request().is_ok());
    let guard = model_guard::LocalOnly::enter();
    assert!(allow_model_request().is_err());
    assert_eq!(guard.attempts(), 1);
    drop(guard);
    assert!(allow_model_request().is_ok());
    let f = Fixture::new();
    let sync = ComcSync(&f.index);
    let job = HockeySyncJob::default();
    let attempts = supervise(
        &job,
        &sync,
        || Ok(()),
        |_, _| {
            allow_model_request()?;
            panic!("unexpected model dispatch")
        },
        || 0,
    );
    assert_eq!(attempts, 1);
    assert_eq!(sync.job_summary(false).unwrap().model_invocations, 1);
}
