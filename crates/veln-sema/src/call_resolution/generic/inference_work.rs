//! Test-only counts include both collection passes and contextual retries.
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct InferenceWork {
    pub(crate) checker_visits: usize,
    pub(crate) instance_queries: usize,
    pub(crate) probe_misses: usize,
}

thread_local! {
    static WORK: Cell<InferenceWork> = Cell::new(InferenceWork::default());
}

pub(crate) fn record_checker_visit() {
    WORK.update(|mut work| {
        work.checker_visits += 1;
        work
    });
}

pub(crate) fn record_instance_query() {
    WORK.update(|mut work| {
        work.instance_queries += 1;
        work
    });
}

pub(crate) fn record_probe_miss() {
    WORK.update(|mut work| {
        work.probe_misses += 1;
        work
    });
}

pub(crate) fn take() -> InferenceWork {
    WORK.take()
}
