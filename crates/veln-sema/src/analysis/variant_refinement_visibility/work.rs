#[cfg(test)]
thread_local! {
    static VISIBILITY_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static VISIBILITY_CANDIDATE_WORK: std::cell::Cell<VisibilityCandidateWork> =
        const { std::cell::Cell::new(VisibilityCandidateWork::new()) };
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct VisibilityCandidateWork {
    pub(crate) root_classification: usize,
    pub(crate) structural_parses: usize,
    pub(crate) candidate_construction: usize,
    pub(crate) occurrence_lookup: usize,
    pub(crate) record_path_nodes: usize,
    pub(crate) structural_path_nodes: usize,
    pub(crate) materialized_structural_path_segments: usize,
    pub(crate) outer_span_selection: usize,
    pub(crate) peak_structural_path_depth: usize,
}

#[cfg(test)]
impl VisibilityCandidateWork {
    const fn new() -> Self {
        Self {
            root_classification: 0,
            structural_parses: 0,
            candidate_construction: 0,
            occurrence_lookup: 0,
            record_path_nodes: 0,
            structural_path_nodes: 0,
            materialized_structural_path_segments: 0,
            outer_span_selection: 0,
            peak_structural_path_depth: 0,
        }
    }
}

#[cfg(test)]
pub(super) fn record_visibility_work(amount: usize) {
    VISIBILITY_WORK.with(|work| work.set(work.get() + amount));
}

#[cfg(test)]
pub(super) fn record_visibility_root_classification(amount: usize) {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.root_classification += amount;
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_visibility_root_classification(_amount: usize) {}

#[cfg(test)]
pub(super) fn record_visibility_structural_parse() {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.structural_parses += 1;
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_visibility_structural_parse() {}

#[cfg(test)]
pub(super) fn record_visibility_path_depth(depth: usize) {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.peak_structural_path_depth = next.peak_structural_path_depth.max(depth);
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_visibility_path_depth(_depth: usize) {}

#[cfg(test)]
pub(super) fn record_visibility_structural_path_node() {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.structural_path_nodes += 1;
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_visibility_structural_path_node() {}

#[cfg(test)]
pub(super) fn record_visibility_structural_path_materialization(amount: usize) {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.materialized_structural_path_segments += amount;
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_visibility_structural_path_materialization(_amount: usize) {}

#[cfg(test)]
pub(super) fn record_outer_span_selection_work(amount: usize) {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.outer_span_selection += amount;
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_outer_span_selection_work(_amount: usize) {}

#[cfg(test)]
pub(super) fn record_visibility_candidate_construction(amount: usize) {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.candidate_construction += amount;
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_visibility_candidate_construction(_amount: usize) {}

#[cfg(test)]
pub(super) fn record_visibility_occurrence_lookup(amount: usize) {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.occurrence_lookup += amount;
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_visibility_occurrence_lookup(_amount: usize) {}

#[cfg(test)]
pub(super) fn record_visibility_path_node_construction(amount: usize) {
    VISIBILITY_CANDIDATE_WORK.with(|work| {
        let mut next = work.get();
        next.record_path_nodes += amount;
        work.set(next);
    });
}

#[cfg(not(test))]
pub(super) fn record_visibility_path_node_construction(_amount: usize) {}

#[cfg(not(test))]
pub(super) fn record_visibility_work(_amount: usize) {}

#[cfg(test)]
pub(crate) fn reset_visibility_work() {
    VISIBILITY_WORK.with(|work| work.set(0));
    VISIBILITY_CANDIDATE_WORK.with(|work| work.set(VisibilityCandidateWork::new()));
}

#[cfg(test)]
pub(crate) fn take_visibility_work() -> usize {
    VISIBILITY_WORK.with(|work| work.replace(0))
}

#[cfg(test)]
pub(crate) fn take_visibility_candidate_work() -> VisibilityCandidateWork {
    VISIBILITY_CANDIDATE_WORK.with(|work| work.replace(VisibilityCandidateWork::new()))
}
