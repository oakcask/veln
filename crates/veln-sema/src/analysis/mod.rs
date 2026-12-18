use std::collections::BTreeMap;

#[path = "../holes.rs"]
mod holes;

use veln_ast::{
    BinaryOp, BodyLine, BodyLineKind, Contract, ContractKind, DictEntry, Expr, ExprKind, Function,
    FunctionKind, IfBranch, MatchArm, NodeId, Pattern, PatternField, PatternKind,
    PredicateRemainder, RecordField, SatisfyClause, SurfaceModule, Visibility,
};
use veln_diagnostics::{Diagnostic, DiagnosticKind, DiagnosticText, JsonValue, Severity};
use veln_source::SourceSpan;

use crate::adt::descriptors::{AdtConstructor, AdtPayloadType};
use crate::adt::registry::ConstructorLookup;
use crate::adt::{type_operations as adt, unification};
use crate::aggregate_type_join::AggregateTypeJoin;
use crate::contracts::{
    ContractCall, ContractValidation, PredicateRemainderTypingContext, contract_calls,
    contract_kind_text, contract_predicate_is_statically_true, is_contract_keyword,
    missing_contract_field, predicate_has_invalid_remainder_operands,
    predicate_has_nonfoldable_remainder_with_remainders, predicate_is_boolean_with_calls,
    predicate_is_statically_false, predicate_is_statically_true,
    predicate_is_statically_true_with_literal_bounds, predicate_literal_is_zero,
    predicate_remainder_operand_mismatch, predicate_rendered_type_with_calls,
    predicate_type_with_remainder_context, predicate_with_folded_literal_remainders,
    referenced_names,
};
use crate::diagnostics::{
    contract_details, effect_details, effect_missing_public_details, handler_details, span_json,
    type_details,
};
use crate::effects::KNOWN_EFFECT_LABELS;
use crate::prelude::{
    float_arithmetic_prelude_name, float_comparison_prelude_name, float_prefix_prelude_name,
    prelude_signature, prelude_signature_with_input,
    qualified_prelude_builtin_signature_with_input_in_package, qualified_prelude_signature,
    qualified_prelude_signature_with_input,
};
use crate::repair_candidates::{
    APPLICATION_POLICY_MANUAL_REVIEW_REQUIRED, APPLICATION_STATUS_UNAPPLIED,
    CANDIDATE_STATUS_QUERY_ONLY, SATISFY_STATUS_BLOCKED_UNTIL_DISCHARGED,
    SATISFY_STATUS_STATICALLY_SATISFIED, application_policy, candidate_blocking_obligations,
    candidate_evidence, candidate_known_limits, candidate_satisfy_status,
};
use crate::semantic_model::{
    Binding, CallOrigin, EffectUse, ExpectedType, ExpectedTypeSource, Type, TypeOrigin,
};
use crate::source_less_lookup::prelude_symbol;
use crate::type_relations::{
    AssignabilityFailure, AssignabilityPathSegment, ComparisonDirection,
    assignability_failure_with_registry, is_assignable_nested_with_registry,
    is_assignable_with_registry,
};
use crate::type_syntax::parse_type_annotation;
use crate::types::{
    CompanionAccessTarget, EffectSignature, FunctionLookup, HandlerPathResolution,
    HandlerSignature, MatchScrutineePatternInference, TypeEnvironment,
    infer_match_scrutinee_type_from_constructor_patterns,
};

#[cfg(feature = "typing-oracle")]
pub(crate) use body::observe_body;
mod body;
pub(crate) mod boundary;
mod handlers;
mod module_values;
mod repair_reasoning;
mod variant_refinement_bases;
mod variant_refinement_visibility;

pub(in crate::analysis) use body::FunctionChecker;
#[cfg(test)]
pub(crate) use body::{
    ConstructorPatternScanWork, RefinedMatchCoverageWork, RefinedMatchDiagnosticWork,
    StablePlaceWork, TransparentAliasWork, reset_constructor_pattern_scan_work,
    reset_ordered_handler_effect_work, reset_refined_match_coverage_work,
    reset_refined_match_diagnostic_work, reset_retained_variant_diagnostic_key_variants,
    reset_stable_place_work, reset_transparent_alias_work, take_constructor_pattern_scan_work,
    take_ordered_handler_effect_work, take_refined_match_coverage_work,
    take_refined_match_diagnostic_work, take_retained_variant_diagnostic_key_variants,
    take_stable_place_work, take_transparent_alias_work,
};
pub(crate) use body::{VariantDiagnosticInterner, check_function_body_with_facts};
#[cfg(test)]
pub(crate) use body::{
    check_function_body, observe_checked_body_recovery, with_call_type_observations,
};
pub(crate) use boundary::{
    annotation_has_schema_primitive, check_declared_effect_labels,
    check_duplicate_constructor_names, check_duplicate_effect_names,
    check_duplicate_function_names, check_duplicate_schema_names, check_duplicate_type_names,
    check_duplicate_use_aliases, check_explicit_type_effect_labels, check_local_type_effect_labels,
    check_module_boundary, check_public_aliases, check_public_function_boundary,
    check_reserved_prelude_aliases, check_schema_field_primitives, check_schema_type_references,
    check_test_declaration_boundary, check_type_effect_labels,
};
pub(crate) use handlers::check_handler_declarations;
#[cfg(feature = "typing-oracle")]
pub(crate) use handlers::observe_clause;
#[cfg(feature = "typing-oracle")]
pub(crate) use module_values::observe_initializer;
#[cfg(test)]
pub(crate) use module_values::{
    ModuleValueAvailabilityWork, reset_module_value_annotation_dedup_work,
    reset_module_value_availability_work, take_module_value_annotation_dedup_work,
    take_module_value_availability_work,
};
pub(crate) use module_values::{
    ModuleValuePublicationCause, ModuleValuePublicationProvenance, check_module_values,
    record_module_value_availability_update, record_module_value_exposure_rebuild,
};
#[cfg(test)]
pub(crate) use variant_refinement_bases::{
    DiagnosticRecordRenderWork, reset_diagnostic_record_render_work,
    take_diagnostic_record_render_work,
};
pub(crate) use variant_refinement_bases::{
    VariantRefinementBaseDiagnostic, annotation_has_invalid_refinement,
    annotation_has_unavailable_refinement_identity_with_context, check_variant_refinement_bases,
    independent_annotation_errors, variant_refinement_is_fully_resolved,
};
pub(crate) use variant_refinement_visibility::{
    adt_has_private_variant_refinement_exposure, adt_publication_dependency_identities,
    check_function_alias_refinement_publication, check_public_adt_variant_refinement_visibility,
    check_public_module_value_refinement_visibility, check_public_variant_refinement_visibility,
    function_depends_on_quarantined_adt, function_has_private_variant_refinement_exposure,
    function_publication_dependency_identities, function_signature_depends_on_quarantined_adt,
    function_signature_has_private_variant_refinement_exposure,
};
#[cfg(test)]
pub(crate) use variant_refinement_visibility::{
    reset_visibility_work, take_visibility_candidate_work, take_visibility_work,
};

fn private_companion_effect_target_diagnostic(
    node_id: String,
    boundary: &'static str,
    effect_path: &str,
    effect: &EffectSignature,
    access: &CompanionAccessTarget,
    span: SourceSpan,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        "effect.private_companion_target",
        Severity::Error,
        DiagnosticKind::Effect,
        format!(
            "private effect `{effect_path}` belongs to `{}` instead of companion target `{}`",
            effect.module_name.clone().unwrap_or_default(),
            access.target_module
        ),
        Some(span),
        JsonValue::object([
            ("phase", JsonValue::string("effect")),
            ("node_id", JsonValue::string(node_id)),
            ("boundary", JsonValue::string(boundary)),
            ("effect", JsonValue::string(effect_path.to_string())),
            (
                "resolved_effect",
                JsonValue::string(effect.qualified_name.clone()),
            ),
            (
                "companion_path",
                JsonValue::string(access.companion_path.clone()),
            ),
            (
                "companion_target_module",
                JsonValue::string(access.target_module.clone()),
            ),
            (
                "effect_module",
                JsonValue::string(effect.module_name.clone().unwrap_or_default()),
            ),
            ("reason", JsonValue::string("companion_target_mismatch")),
        ]),
    );
    add_companion_target_related(&mut diagnostic, access, "effects");
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("effect_declaration")),
        (
            "message",
            JsonValue::string(format!(
                "Private effect `{}` is declared here.",
                effect.qualified_name
            )),
        ),
        ("effect", JsonValue::string(effect.qualified_name.clone())),
        ("span", span_json(&effect.span)),
    ]));
    diagnostic
}

fn private_companion_handler_target_diagnostic(
    node_id: String,
    boundary: &'static str,
    handler_path: &str,
    handler: &HandlerSignature,
    access: &CompanionAccessTarget,
    span: SourceSpan,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        "handler.private_companion_target",
        Severity::Error,
        DiagnosticKind::Effect,
        format!(
            "private handler `{handler_path}` belongs to `{}` instead of companion target `{}`",
            handler.module_name.clone().unwrap_or_default(),
            access.target_module
        ),
        Some(span),
        JsonValue::object([
            ("phase", JsonValue::string("effect")),
            ("node_id", JsonValue::string(node_id)),
            ("boundary", JsonValue::string(boundary)),
            ("handler", JsonValue::string(handler_path.to_string())),
            (
                "resolved_handler",
                JsonValue::string(handler.qualified_name.clone()),
            ),
            (
                "companion_path",
                JsonValue::string(access.companion_path.clone()),
            ),
            (
                "companion_target_module",
                JsonValue::string(access.target_module.clone()),
            ),
            (
                "handler_module",
                JsonValue::string(handler.module_name.clone().unwrap_or_default()),
            ),
            ("reason", JsonValue::string("companion_target_mismatch")),
        ]),
    );
    add_companion_target_related(&mut diagnostic, access, "handlers");
    diagnostic
}

fn add_companion_target_related(
    diagnostic: &mut Diagnostic,
    access: &CompanionAccessTarget,
    private_subject: &str,
) {
    diagnostic.related.push(JsonValue::object([
        ("kind", JsonValue::string("companion_target")),
        (
            "message",
            JsonValue::string(format!(
                "This test companion may access private {private_subject} only from target module `{}`.", access.target_module
            )),
        ),
        (
            "companion_path",
            JsonValue::string(access.companion_path.clone()),
        ),
        (
            "companion_target_module",
            JsonValue::string(access.target_module.clone()),
        ),
    ]));
}
