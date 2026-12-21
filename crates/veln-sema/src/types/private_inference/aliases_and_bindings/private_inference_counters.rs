use super::Cell;

thread_local! {
    static SIGNATURE_LOOKUP_STEPS: Cell<usize> = const { Cell::new(0) };
    static BODY_RETURN_SCANS: Cell<usize> = const { Cell::new(0) };
    static CALL_SITE_DISCOVERY_SCANS: Cell<usize> = const { Cell::new(0) };
    static OMITTED_RETURN_ARGUMENT_RECHECKS: Cell<usize> = const { Cell::new(0) };
    static ANNOTATED_INITIALIZER_RECHECKS: Cell<usize> = const { Cell::new(0) };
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
    pub(crate) body_return_scans: usize,
    pub(crate) call_site_discovery_scans: usize,
    pub(crate) omitted_return_argument_rechecks: usize,
    pub(crate) annotated_initializer_rechecks: usize,
    pub(crate) call_site_scans: usize,
    pub(crate) callsite_builtin_presence_steps: usize,
    pub(crate) private_reference_candidate_scans: usize,
    pub(crate) private_reference_index_scans: usize,
    pub(crate) prelude_callback_discovery_scans: usize,
    pub(crate) prelude_callback_scans: usize,
}

pub(crate) fn reset() {
    SIGNATURE_LOOKUP_STEPS.set(0);
    BODY_RETURN_SCANS.set(0);
    CALL_SITE_DISCOVERY_SCANS.set(0);
    CALL_SITE_SCANS.set(0);
    ANNOTATED_INITIALIZER_RECHECKS.set(0);
    OMITTED_RETURN_ARGUMENT_RECHECKS.set(0);
    CALLSITE_BUILTIN_PRESENCE_STEPS.set(0);
    PRIVATE_REFERENCE_CANDIDATE_SCANS.set(0);
    PRIVATE_REFERENCE_INDEX_SCANS.set(0);
    PRELUDE_CALLBACK_DISCOVERY_SCANS.set(0);
    PRELUDE_CALLBACK_SCANS.set(0);
}

pub(crate) fn snapshot() -> Snapshot {
    Snapshot {
        signature_lookup_steps: SIGNATURE_LOOKUP_STEPS.get(),
        body_return_scans: BODY_RETURN_SCANS.get(),
        call_site_discovery_scans: CALL_SITE_DISCOVERY_SCANS.get(),
        omitted_return_argument_rechecks: OMITTED_RETURN_ARGUMENT_RECHECKS.get(),
        annotated_initializer_rechecks: ANNOTATED_INITIALIZER_RECHECKS.get(),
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

pub(crate) fn record_body_return_scan() {
    BODY_RETURN_SCANS.set(BODY_RETURN_SCANS.get() + 1);
}

pub(crate) fn record_call_site_discovery_scan() {
    CALL_SITE_DISCOVERY_SCANS.set(CALL_SITE_DISCOVERY_SCANS.get() + 1);
}

pub(crate) fn record_annotated_initializer_recheck() {
    ANNOTATED_INITIALIZER_RECHECKS.set(ANNOTATED_INITIALIZER_RECHECKS.get() + 1);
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

pub(crate) fn record_omitted_return_argument_recheck() {
    OMITTED_RETURN_ARGUMENT_RECHECKS.set(OMITTED_RETURN_ARGUMENT_RECHECKS.get() + 1);
}
