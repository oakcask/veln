use super::Cell;

thread_local! {
    static SIGNATURE_LOOKUP_STEPS: Cell<usize> = const { Cell::new(0) };
    static BODY_RETURN_DEPENDENT_EDGES: Cell<usize> = const { Cell::new(0) };
    static BODY_RETURN_LINES: Cell<usize> = const { Cell::new(0) };
    static BODY_RETURN_SCANS: Cell<usize> = const { Cell::new(0) };
    static BODY_RETURN_SNAPSHOTS: Cell<usize> = const { Cell::new(0) };
    static BODY_RETURN_SNAPSHOT_SIGNATURES: Cell<usize> = const { Cell::new(0) };
    static CALL_SITE_DISCOVERY_SCANS: Cell<usize> = const { Cell::new(0) };
    static CALL_SITE_LINES: Cell<usize> = const { Cell::new(0) };
    static CALL_SITE_SNAPSHOTS: Cell<usize> = const { Cell::new(0) };
    static CALL_SITE_SNAPSHOT_SIGNATURES: Cell<usize> = const { Cell::new(0) };
    static TRIAL_CALL_SITE_SCHEDULE_EDGES: Cell<usize> = const { Cell::new(0) };
    static TRIAL_CALL_SITE_INDEX_SCANS: Cell<usize> = const { Cell::new(0) };
    static CALL_SITE_SCANS: Cell<usize> = const { Cell::new(0) };
    static CALLSITE_BUILTIN_PRESENCE_STEPS: Cell<usize> = const { Cell::new(0) };
    static PRIVATE_REFERENCE_CANDIDATE_SCANS: Cell<usize> = const { Cell::new(0) };
    static PRIVATE_REFERENCE_INDEX_SCANS: Cell<usize> = const { Cell::new(0) };
    static PRELUDE_CALLBACK_DISCOVERY_SCANS: Cell<usize> = const { Cell::new(0) };
    static PRELUDE_CALLBACK_SCANS: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) signature_lookup_steps: usize,
    pub(crate) body_return_dependent_edges: usize,
    pub(crate) body_return_lines: usize,
    pub(crate) body_return_scans: usize,
    pub(crate) body_return_snapshots: usize,
    pub(crate) body_return_snapshot_signatures: usize,
    pub(crate) call_site_discovery_scans: usize,
    pub(crate) call_site_lines: usize,
    pub(crate) call_site_snapshots: usize,
    pub(crate) call_site_snapshot_signatures: usize,
    pub(crate) trial_call_site_schedule_edges: usize,
    pub(crate) trial_call_site_index_scans: usize,
    pub(crate) call_site_scans: usize,
    pub(crate) callsite_builtin_presence_steps: usize,
    pub(crate) private_reference_candidate_scans: usize,
    pub(crate) private_reference_index_scans: usize,
    pub(crate) prelude_callback_discovery_scans: usize,
    pub(crate) prelude_callback_scans: usize,
}

pub(crate) fn reset() {
    SIGNATURE_LOOKUP_STEPS.set(0);
    BODY_RETURN_DEPENDENT_EDGES.set(0);
    BODY_RETURN_LINES.set(0);
    BODY_RETURN_SCANS.set(0);
    BODY_RETURN_SNAPSHOTS.set(0);
    BODY_RETURN_SNAPSHOT_SIGNATURES.set(0);
    CALL_SITE_DISCOVERY_SCANS.set(0);
    CALL_SITE_LINES.set(0);
    CALL_SITE_SNAPSHOTS.set(0);
    CALL_SITE_SNAPSHOT_SIGNATURES.set(0);
    TRIAL_CALL_SITE_SCHEDULE_EDGES.set(0);
    TRIAL_CALL_SITE_INDEX_SCANS.set(0);
    CALL_SITE_SCANS.set(0);
    CALLSITE_BUILTIN_PRESENCE_STEPS.set(0);
    PRIVATE_REFERENCE_CANDIDATE_SCANS.set(0);
    PRIVATE_REFERENCE_INDEX_SCANS.set(0);
    PRELUDE_CALLBACK_DISCOVERY_SCANS.set(0);
    PRELUDE_CALLBACK_SCANS.set(0);
}

pub(crate) fn snapshot() -> Snapshot {
    Snapshot {
        signature_lookup_steps: SIGNATURE_LOOKUP_STEPS.get(),
        body_return_dependent_edges: BODY_RETURN_DEPENDENT_EDGES.get(),
        body_return_lines: BODY_RETURN_LINES.get(),
        body_return_scans: BODY_RETURN_SCANS.get(),
        body_return_snapshots: BODY_RETURN_SNAPSHOTS.get(),
        body_return_snapshot_signatures: BODY_RETURN_SNAPSHOT_SIGNATURES.get(),
        call_site_discovery_scans: CALL_SITE_DISCOVERY_SCANS.get(),
        call_site_lines: CALL_SITE_LINES.get(),
        call_site_snapshots: CALL_SITE_SNAPSHOTS.get(),
        call_site_snapshot_signatures: CALL_SITE_SNAPSHOT_SIGNATURES.get(),
        trial_call_site_schedule_edges: TRIAL_CALL_SITE_SCHEDULE_EDGES.get(),
        trial_call_site_index_scans: TRIAL_CALL_SITE_INDEX_SCANS.get(),
        call_site_scans: CALL_SITE_SCANS.get(),
        callsite_builtin_presence_steps: CALLSITE_BUILTIN_PRESENCE_STEPS.get(),
        private_reference_candidate_scans: PRIVATE_REFERENCE_CANDIDATE_SCANS.get(),
        private_reference_index_scans: PRIVATE_REFERENCE_INDEX_SCANS.get(),
        prelude_callback_discovery_scans: PRELUDE_CALLBACK_DISCOVERY_SCANS.get(),
        prelude_callback_scans: PRELUDE_CALLBACK_SCANS.get(),
    }
}

pub(crate) fn record_signature_lookup_step() {
    SIGNATURE_LOOKUP_STEPS.set(SIGNATURE_LOOKUP_STEPS.get() + 1);
}

pub(crate) fn record_body_return_dependent_edge() {
    BODY_RETURN_DEPENDENT_EDGES.set(BODY_RETURN_DEPENDENT_EDGES.get() + 1);
}

pub(crate) fn record_body_return_line() {
    BODY_RETURN_LINES.set(BODY_RETURN_LINES.get() + 1);
}

pub(crate) fn record_body_return_scan() {
    BODY_RETURN_SCANS.set(BODY_RETURN_SCANS.get() + 1);
}

pub(crate) fn record_body_return_snapshot(signatures: usize) {
    BODY_RETURN_SNAPSHOTS.set(BODY_RETURN_SNAPSHOTS.get() + 1);
    BODY_RETURN_SNAPSHOT_SIGNATURES.set(BODY_RETURN_SNAPSHOT_SIGNATURES.get() + signatures);
}

pub(crate) fn record_call_site_discovery_scan() {
    CALL_SITE_DISCOVERY_SCANS.set(CALL_SITE_DISCOVERY_SCANS.get() + 1);
}

pub(crate) fn record_call_site_scan() {
    CALL_SITE_SCANS.set(CALL_SITE_SCANS.get() + 1);
}

pub(crate) fn record_callsite_builtin_presence_step() {
    CALLSITE_BUILTIN_PRESENCE_STEPS.set(CALLSITE_BUILTIN_PRESENCE_STEPS.get() + 1);
}

pub(crate) fn record_private_reference_candidate_scan() {
    PRIVATE_REFERENCE_CANDIDATE_SCANS.set(PRIVATE_REFERENCE_CANDIDATE_SCANS.get() + 1);
}

pub(crate) fn record_private_reference_index_scan() {
    PRIVATE_REFERENCE_INDEX_SCANS.set(PRIVATE_REFERENCE_INDEX_SCANS.get() + 1);
}

pub(crate) fn record_prelude_callback_discovery_scan() {
    PRELUDE_CALLBACK_DISCOVERY_SCANS.set(PRELUDE_CALLBACK_DISCOVERY_SCANS.get() + 1);
}

pub(crate) fn record_prelude_callback_scan() {
    PRELUDE_CALLBACK_SCANS.set(PRELUDE_CALLBACK_SCANS.get() + 1);
}

pub(crate) fn record_call_site_line() {
    CALL_SITE_LINES.set(CALL_SITE_LINES.get() + 1);
}

pub(crate) fn record_call_site_snapshot(signatures: usize) {
    CALL_SITE_SNAPSHOTS.set(CALL_SITE_SNAPSHOTS.get() + 1);
    CALL_SITE_SNAPSHOT_SIGNATURES.set(CALL_SITE_SNAPSHOT_SIGNATURES.get() + signatures);
}

pub(crate) fn record_trial_call_site_index_scan() {
    TRIAL_CALL_SITE_INDEX_SCANS.set(TRIAL_CALL_SITE_INDEX_SCANS.get() + 1);
}

pub(crate) fn record_trial_call_site_schedule_edge() {
    TRIAL_CALL_SITE_SCHEDULE_EDGES.set(TRIAL_CALL_SITE_SCHEDULE_EDGES.get() + 1);
}
