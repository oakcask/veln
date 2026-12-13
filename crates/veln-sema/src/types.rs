pub(crate) mod admission;
pub(crate) mod call_query_facts;
pub(crate) use call_query_facts::LocalAnnotationAcceptance;
mod effect_call_resolution;
mod effect_inference;
pub(crate) mod environment;
mod expression_effects;
pub(crate) mod private_inference;
pub(crate) mod public_aliases;
use public_aliases::{function_alias_declarations, function_alias_declarations_with_target_filter};
pub(crate) mod schema_types;
mod signature_collection;
mod type_case_recovery;
pub(crate) use signature_collection::canonicalize_type_effects_in_owner;
#[cfg(test)]
pub(crate) use signature_collection::{
    reset_type_canonicalization_visits, reset_variant_canonicalization_lookups,
    take_type_canonicalization_visits, take_variant_canonicalization_lookups,
};
pub(crate) mod signatures;
mod standard_environment;
mod symbols;

pub(crate) use effect_call_resolution::companion_access_targets;
use effect_call_resolution::*;
use effect_inference::{EffectDependencyNode, infer_function_and_private_handler_effects};
pub(crate) use effect_inference::{canonical_user_effect_label, imported_effect_is_visible};
pub(crate) use environment::*;
use expression_effects::*;
pub(crate) use private_inference::*;
use private_inference::{function_signature_params, function_signature_path};
pub(crate) use schema_types::*;
pub(crate) use signatures::*;
#[cfg(test)]
use standard_environment::is_standard_module_name;
pub use standard_environment::*;
use standard_environment::{
    application_module_is_empty, module_standard_names,
    module_without_reusable_standard_declarations, reusable_standard_module_names_for,
    selected_standard_access_targets, selected_standard_facts, valid_value_binding_name,
};
use symbols::*;

use crate::schema::*;

#[cfg(test)]
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

use veln_ast::{
    BodyLineKind, EffectDecl, Expr, ExprKind, Function, FunctionKind, HandlerDecl, InvalidName,
    PatternKind, PublicAlias, PublicAliasKind, ResolvedImportOwner, SchemaDecl, SchemaField,
    SurfaceModule, TypeDecl, UseDecl, Visibility,
};
use veln_project::{classify_companion_source, companion_access_target};
use veln_source::{SourcePath, SourceSpan};

use crate::semantic_model::{Binding, Type};

fn record_scoped_binding_count(bindings: &[Binding]) {
    #[cfg(test)]
    crate::semantic_model::record_scoped_binding_count(bindings.len());
    #[cfg(not(test))]
    let _ = bindings;
}

#[cfg(test)]
pub(crate) mod effect_inference_counters {
    use super::*;

    thread_local! {
        static COMPARISON_GROUP_EXPRESSIONS: Cell<usize> = const { Cell::new(0) };
        static COUPLED_PRIVATE_REINFERENCE_FUNCTIONS: Cell<usize> = const { Cell::new(0) };
        static COUPLED_RELEASE_PROBES: Cell<usize> = const { Cell::new(0) };
        static COUPLED_RELEASE_PROBE_FUNCTIONS: Cell<usize> = const { Cell::new(0) };
        static COUPLED_RELEASE_FALLBACKS: Cell<usize> = const { Cell::new(0) };
        static COUPLED_REPLAY_PLAN_FUNCTIONS: Cell<usize> = const { Cell::new(0) };
        static COUPLED_REPLAY_SIGNATURE_COPIES: Cell<usize> = const { Cell::new(0) };
        static COUPLED_REPLAY_WITNESS_ENTRIES: Cell<usize> = const { Cell::new(0) };
        static FUNCTION_LOOKUP_WORK: Cell<usize> = const { Cell::new(0) };
        static ARGUMENT_SIGNATURE_COPIES: Cell<usize> = const { Cell::new(0) };
        static DEPENDENCY_DISCOVERY_SCANS: Cell<usize> = const { Cell::new(0) };
        static FUNCTION_BODY_COLLECTIONS: Cell<usize> = const { Cell::new(0) };
        static HANDLER_OPERATION_CLAUSE_EVALUATIONS: Cell<usize> = const { Cell::new(0) };
        static CHANGED_REEVALUATIONS: Cell<usize> = const { Cell::new(0) };
        static HANDLED_EFFECT_STACK_WORK: Cell<usize> = const { Cell::new(0) };
        static HANDLED_EFFECT_MEMBERSHIP_WORK: Cell<usize> = const { Cell::new(0) };
        static ORBIT_SNAPSHOTS: Cell<usize> = const { Cell::new(0) };
        static ORBIT_SNAPSHOT_ENTRIES: Cell<usize> = const { Cell::new(0) };
        static ORBIT_HASH_WORK: Cell<usize> = const { Cell::new(0) };
        static ORBIT_EQUALITY_WORK: Cell<usize> = const { Cell::new(0) };
        static ORBIT_PEAK_ENTRIES: Cell<usize> = const { Cell::new(0) };
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) struct Snapshot {
        // Driver input volume, not the number of internal fixed-point waves.
        // Existing body/graph counters also include every local trial; actual
        // private body scans are counted by private_inference_counters.
        pub(crate) comparison_group_expressions: usize,
        pub(crate) coupled_private_reinference_functions: usize,
        pub(crate) coupled_release_probes: usize,
        pub(crate) coupled_release_probe_functions: usize,
        pub(crate) coupled_release_fallbacks: usize,
        pub(crate) coupled_replay_plan_functions: usize,
        pub(crate) coupled_replay_signature_copies: usize,
        pub(crate) coupled_replay_witness_entries: usize,
        pub(crate) function_lookup_work: usize,
        pub(crate) argument_signature_copies: usize,
        pub(crate) dependency_discovery_scans: usize,
        pub(crate) function_body_collections: usize,
        pub(crate) handler_operation_clause_evaluations: usize,
        pub(crate) changed_reevaluations: usize,
        pub(crate) handled_effect_stack_work: usize,
        pub(crate) handled_effect_membership_work: usize,
        // Orbit metrics count logical checkpoint entries and labels visited,
        // not bytes, total heap storage, or all string equality operations.
        pub(crate) orbit_snapshots: usize,
        pub(crate) orbit_snapshot_entries: usize,
        pub(crate) orbit_hash_work: usize,
        pub(crate) orbit_equality_work: usize,
        pub(crate) orbit_peak_entries: usize,
    }

    pub(crate) fn reset() {
        COMPARISON_GROUP_EXPRESSIONS.set(0);
        COUPLED_PRIVATE_REINFERENCE_FUNCTIONS.set(0);
        COUPLED_RELEASE_PROBES.set(0);
        COUPLED_RELEASE_PROBE_FUNCTIONS.set(0);
        COUPLED_RELEASE_FALLBACKS.set(0);
        COUPLED_REPLAY_PLAN_FUNCTIONS.set(0);
        COUPLED_REPLAY_SIGNATURE_COPIES.set(0);
        COUPLED_REPLAY_WITNESS_ENTRIES.set(0);
        FUNCTION_LOOKUP_WORK.set(0);
        ARGUMENT_SIGNATURE_COPIES.set(0);
        DEPENDENCY_DISCOVERY_SCANS.set(0);
        FUNCTION_BODY_COLLECTIONS.set(0);
        HANDLER_OPERATION_CLAUSE_EVALUATIONS.set(0);
        CHANGED_REEVALUATIONS.set(0);
        HANDLED_EFFECT_STACK_WORK.set(0);
        HANDLED_EFFECT_MEMBERSHIP_WORK.set(0);
        ORBIT_SNAPSHOTS.set(0);
        ORBIT_SNAPSHOT_ENTRIES.set(0);
        ORBIT_HASH_WORK.set(0);
        ORBIT_EQUALITY_WORK.set(0);
        ORBIT_PEAK_ENTRIES.set(0);
    }

    pub(crate) fn snapshot() -> Snapshot {
        Snapshot {
            comparison_group_expressions: COMPARISON_GROUP_EXPRESSIONS.get(),
            coupled_private_reinference_functions: COUPLED_PRIVATE_REINFERENCE_FUNCTIONS.get(),
            coupled_release_probes: COUPLED_RELEASE_PROBES.get(),
            coupled_release_probe_functions: COUPLED_RELEASE_PROBE_FUNCTIONS.get(),
            coupled_release_fallbacks: COUPLED_RELEASE_FALLBACKS.get(),
            coupled_replay_plan_functions: COUPLED_REPLAY_PLAN_FUNCTIONS.get(),
            coupled_replay_signature_copies: COUPLED_REPLAY_SIGNATURE_COPIES.get(),
            coupled_replay_witness_entries: COUPLED_REPLAY_WITNESS_ENTRIES.get(),
            function_lookup_work: FUNCTION_LOOKUP_WORK.get(),
            argument_signature_copies: ARGUMENT_SIGNATURE_COPIES.get(),
            dependency_discovery_scans: DEPENDENCY_DISCOVERY_SCANS.get(),
            function_body_collections: FUNCTION_BODY_COLLECTIONS.get(),
            handler_operation_clause_evaluations: HANDLER_OPERATION_CLAUSE_EVALUATIONS.get(),
            changed_reevaluations: CHANGED_REEVALUATIONS.get(),
            handled_effect_stack_work: HANDLED_EFFECT_STACK_WORK.get(),
            handled_effect_membership_work: HANDLED_EFFECT_MEMBERSHIP_WORK.get(),
            orbit_snapshots: ORBIT_SNAPSHOTS.get(),
            orbit_snapshot_entries: ORBIT_SNAPSHOT_ENTRIES.get(),
            orbit_hash_work: ORBIT_HASH_WORK.get(),
            orbit_equality_work: ORBIT_EQUALITY_WORK.get(),
            orbit_peak_entries: ORBIT_PEAK_ENTRIES.get(),
        }
    }

    pub(crate) fn record_comparison_group_expression() {
        COMPARISON_GROUP_EXPRESSIONS.set(COMPARISON_GROUP_EXPRESSIONS.get() + 1);
    }

    pub(crate) fn record_coupled_private_reinference_functions(count: usize) {
        COUPLED_PRIVATE_REINFERENCE_FUNCTIONS
            .set(COUPLED_PRIVATE_REINFERENCE_FUNCTIONS.get() + count);
    }

    pub(crate) fn record_coupled_release_probes(count: usize) {
        COUPLED_RELEASE_PROBES.set(COUPLED_RELEASE_PROBES.get() + count);
    }

    pub(crate) fn record_coupled_release_probe_functions(count: usize) {
        COUPLED_RELEASE_PROBE_FUNCTIONS.set(COUPLED_RELEASE_PROBE_FUNCTIONS.get() + count);
    }

    pub(crate) fn record_coupled_release_fallbacks(count: usize) {
        COUPLED_RELEASE_FALLBACKS.set(COUPLED_RELEASE_FALLBACKS.get() + count);
    }

    pub(crate) fn record_coupled_replay_plan_functions(count: usize) {
        COUPLED_REPLAY_PLAN_FUNCTIONS.set(COUPLED_REPLAY_PLAN_FUNCTIONS.get() + count);
    }

    pub(crate) fn record_coupled_replay_signature_copies(count: usize) {
        COUPLED_REPLAY_SIGNATURE_COPIES.set(COUPLED_REPLAY_SIGNATURE_COPIES.get() + count);
    }

    pub(crate) fn record_coupled_replay_witness_entries(count: usize) {
        COUPLED_REPLAY_WITNESS_ENTRIES.set(COUPLED_REPLAY_WITNESS_ENTRIES.get() + count);
    }

    pub(super) fn record_orbit_snapshot(entries: usize, retained: usize) {
        ORBIT_SNAPSHOTS.set(ORBIT_SNAPSHOTS.get() + 1);
        ORBIT_SNAPSHOT_ENTRIES.set(ORBIT_SNAPSHOT_ENTRIES.get() + entries);
        ORBIT_PEAK_ENTRIES.set(ORBIT_PEAK_ENTRIES.get().max(retained));
    }

    pub(super) fn record_orbit_hash_work(entries: usize) {
        ORBIT_HASH_WORK.set(ORBIT_HASH_WORK.get() + entries);
    }

    pub(super) fn record_orbit_equality_work(entries: usize) {
        ORBIT_EQUALITY_WORK.set(ORBIT_EQUALITY_WORK.get() + entries);
    }

    pub(super) fn record_function_lookup_work() {
        FUNCTION_LOOKUP_WORK.set(FUNCTION_LOOKUP_WORK.get() + 1);
    }

    pub(crate) fn record_argument_signature_copies(count: usize) {
        ARGUMENT_SIGNATURE_COPIES.set(ARGUMENT_SIGNATURE_COPIES.get() + count);
    }

    pub(super) fn record_dependency_discovery_scan() {
        DEPENDENCY_DISCOVERY_SCANS.set(DEPENDENCY_DISCOVERY_SCANS.get() + 1);
    }

    pub(super) fn record_function_body_collection() {
        FUNCTION_BODY_COLLECTIONS.set(FUNCTION_BODY_COLLECTIONS.get() + 1);
    }

    pub(super) fn record_handler_operation_clause_evaluation() {
        HANDLER_OPERATION_CLAUSE_EVALUATIONS.set(HANDLER_OPERATION_CLAUSE_EVALUATIONS.get() + 1);
    }

    pub(super) fn record_changed_reevaluation() {
        CHANGED_REEVALUATIONS.set(CHANGED_REEVALUATIONS.get() + 1);
    }

    pub(super) fn record_handled_effect_stack_work(entries: usize) {
        HANDLED_EFFECT_STACK_WORK.set(HANDLED_EFFECT_STACK_WORK.get() + entries);
    }

    pub(super) fn record_handled_effect_membership_work() {
        HANDLED_EFFECT_MEMBERSHIP_WORK.set(HANDLED_EFFECT_MEMBERSHIP_WORK.get() + 1);
    }
}

#[cfg(test)]
#[path = "types/tests.rs"]
mod tests;

// Build source-less schemes with the same owner-aware signature collector as
// loaded declarations, without running private/effect inference recursively.
pub(crate) fn source_prelude_scheme_signatures(
    module: &SurfaceModule,
) -> HashMap<String, FunctionSignature> {
    signature_collection::ordinary_function_signatures(
        module,
        signature_collection::FunctionSignaturePurpose::TypeChecking,
        &[],
        &crate::adt::registry::AdtRegistry::from_module(module),
        &BTreeMap::new(),
    )
    .into_iter()
    .filter(|signature| !signature.type_parameters.is_empty())
    .map(|mut signature| {
        signature.lowering = signatures::FunctionLowering::PreludeBuiltin;
        signature.target_name = signature.name.clone();
        (signature.name.clone(), signature)
    })
    .collect()
}

#[cfg(feature = "typing-oracle")]
pub(crate) fn oracle_extend_effects(target: &mut Vec<String>, effects: &[String]) {
    for effect in effects {
        effect_call_resolution::push_unique_effect(target, effect);
    }
}
