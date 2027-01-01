//! This scope belongs to the synchronous COMC worker, including its retry and error paths.
//! Check before the host can launch another thread or dispatch an inference request.
use std::cell::Cell;

thread_local! {
    static ATTEMPTS: Cell<Option<u32>> = const { Cell::new(None) };
}

pub(super) struct LocalOnly(Option<u32>);

impl LocalOnly {
    pub(super) fn enter() -> Self {
        Self(ATTEMPTS.replace(Some(0)))
    }

    pub(super) fn attempts(&self) -> u32 {
        ATTEMPTS.get().unwrap_or_default()
    }
}

impl Drop for LocalOnly {
    fn drop(&mut self) {
        ATTEMPTS.set(self.0);
    }
}

pub(crate) fn allow_model_request() -> Result<(), String> {
    if let Some(attempts) = ATTEMPTS.get() {
        ATTEMPTS.set(Some(attempts.saturating_add(1)));
        return Err("COMC sync cannot call a model.".into());
    }
    Ok(())
}
