use std::collections::{BTreeSet, HashMap};

use veln_ast::{BodyLine, Param};

use super::boundary::{
    duplicate_name_diagnostic, exact_width_binary_primitive_name,
    exact_width_schema_primitive_diagnostic, format_neutral_schema_encode_helper_diagnostic,
    lowercase_schema_primitive_position_diagnostic,
};
use super::repair_reasoning::*;
use super::*;
use crate::effect_rows::{
    call_bound_effect_row, instantiate_effect_rows, instantiate_effect_rows_in_type,
    mask_call_bound_effect_row, solve_call_bound_effect_row,
};
use crate::effects::prelude_effect_origin;
use crate::schema::primitives::lowercase_schema_primitive;
use crate::source_less_lookup::qualified_symbol;
use crate::types::signatures::{
    EffectOperationSignature, EffectSignature, FunctionSignature, ModuleValueIdentity,
    SCHEMA_NEUTRAL_ENCODE_TARGET_PREFIX, SchemaReferenceErrorKind, UserEffectPathResolution,
};

type LocalNameDeclaration = (String, SourceSpan);
type ScopedLocalName = (String, Option<LocalNameDeclaration>);

#[cfg(test)]
pub(crate) fn check_function_body(
    function: &Function,
    environment: &TypeEnvironment,
    variant_diagnostics: &mut VariantDiagnosticInterner,
) -> Vec<Diagnostic> {
    check_function_body_with_facts(function, environment, variant_diagnostics).diagnostics
}

#[cfg(feature = "typing-oracle")]
pub(crate) fn observe_body(
    function: &Function,
    environment: &TypeEnvironment,
    variant_diagnostics: &mut VariantDiagnosticInterner,
    observations: crate::typing_oracle::observations::Body,
) -> crate::typing_oracle::observations::Body {
    let mut checker =
        FunctionChecker::for_source_declaration(function, environment, variant_diagnostics);
    checker.start_observation(observations);
    checker.check_body();
    checker.check_unavailable_constructor_patterns();
    checker.finish_observation()
}

pub(crate) struct FunctionBodyAnalysis {
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) checked_call_types: crate::semantic_model::FunctionCallTypes,
}

pub(crate) fn check_function_body_with_facts(
    function: &Function,
    environment: &TypeEnvironment,
    variant_diagnostics: &mut VariantDiagnosticInterner,
) -> FunctionBodyAnalysis {
    let mut checker =
        FunctionChecker::for_source_declaration(function, environment, variant_diagnostics);
    checker.check_body();
    checker.check_unavailable_constructor_patterns();
    FunctionBodyAnalysis {
        diagnostics: std::mem::take(&mut checker.diagnostics),
        checked_call_types: std::mem::take(&mut checker.checked_call_types),
    }
}

fn json_string_field_is(value: &JsonValue, field: &str, expected: &str) -> bool {
    matches!(
        value,
        JsonValue::Object(entries) if entries.iter().any(|(name, value)| {
            name == field && value.as_text() == Some(expected)
        })
    )
}

#[cfg(feature = "typing-oracle")]
fn observed_diagnostic_node(diagnostic: &Diagnostic, prefix: &str) -> Option<u32> {
    diagnostic
        .details
        .as_object()?
        .iter()
        .find(|(field, _)| field == "node_id")?
        .1
        .as_text()?
        .strip_prefix(prefix)?
        .parse()
        .ok()
}

fn valid_value_binding_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
}

fn invalid_value_binding_name(name: &str) -> bool {
    !valid_value_binding_name(name)
}

fn inferred_control_flow_recovery_type(ty: &Type) -> Type {
    match ty {
        Type::VariantRefinement {
            name,
            identity,
            args,
            ..
        } => Type::resolved_named(name.clone(), identity.clone(), args.to_vec()),
        ty => ty.clone(),
    }
}

fn inferred_aggregate_member_type_with_expected(
    ty: Type,
    expected: &Type,
    adts: &crate::adt::registry::AdtRegistry,
) -> Type {
    if expected != &Type::Unknown
        && !expected.contains_unknown()
        && is_assignable_with_registry(expected, &ty, adts)
    {
        expected.clone()
    } else {
        ty
    }
}

fn literal_or_unit_pattern_type(pattern: &Pattern) -> Option<Type> {
    match &pattern.kind {
        PatternKind::StringLiteral(_) => Some(Type::string()),
        PatternKind::IntLiteral(_) => Some(Type::int()),
        PatternKind::FloatLiteral { .. } => Some(Type::float()),
        PatternKind::BoolLiteral(_) => Some(Type::bool()),
        PatternKind::Unit => Some(Type::unit()),
        _ => None,
    }
}

fn literal_or_unit_pattern_is_compatible(
    pattern: &Pattern,
    expected: &Type,
    adts: &crate::adt::registry::AdtRegistry,
) -> Option<bool> {
    let actual = literal_or_unit_pattern_type(pattern)?;
    Some(expected != &Type::Unknown && is_assignable_with_registry(expected, &actual, adts))
}

pub(in crate::analysis) struct FunctionChecker<'a> {
    pub(super) function: &'a Function,
    pub(super) environment: &'a TypeEnvironment,
    pub(super) resolution_uses: std::sync::Arc<[veln_ast::UseDecl]>,
    pub(super) supports_callsite_modifier: bool,
    pub(super) annotation_owner_prevalidated: bool,
    pub(super) declaration_types_are_quarantined: bool,
    pub(super) type_parameter_context: crate::types::TypeParameterIdentityContext<'a>,
    pub(super) bindings: Vec<Binding>,
    binding_inference_transactions: Vec<BindingInferenceTransaction>,
    // Collect incomplete argument contexts once before nested completion.
    retry_generic_arguments: bool,
    lexical_numeric_shapes: crate::operator_rules::LexicalNumericShapes,
    // Name resolution may already have reported an invalid explicit type, or
    // checked lowering may own an arity diagnostic. Such calls still reject
    // enclosing arguments without emitting another diagnostic here.
    rejected_call_applications: usize,
    // Only failed value producers can introduce negative paths. Keep clean
    // arithmetic/call trees off the disposable provenance inference path.
    value_provenance_required: bool,
    cyclic_argument_replay: Option<veln_ast::NodeId>,
    // Semantic annotation refusals may already have diagnostics from an owner
    // validation phase. Keep them observable to enclosing call transactions.
    annotations_accepted: bool,
    binding_inference_changes: Vec<BindingInferenceChange>,
    binding_positions: HashMap<String, Vec<usize>>,
    next_stable_record_root: usize,
    next_transparent_alias_group: usize,
    transparent_alias_groups: Vec<TransparentAliasGroup>,
    transparent_alias_refinement_frames: Vec<usize>,
    stable_place_keys: HashMap<StablePlaceKey, usize>,
    // Reverse lookup supports referenced-place capture without scanning the graph.
    stable_place_origins: Vec<StablePlaceKey>,
    stable_place_feasible_types: HashMap<usize, StablePlaceFeasibleType>,
    stable_place_refinements: HashMap<usize, Vec<Type>>,
    stable_place_refinement_frames: Vec<usize>,
    last_inferred_stable_place: Option<(NodeId, usize)>,
    invalid_binding_recoveries: Vec<InvalidBindingRecovery>,
    omitted_local_bindings: Vec<OmittedLocalBinding>,
    pub(super) local_names: BTreeMap<String, LocalNameDeclaration>,
    local_name_scopes: Vec<Vec<ScopedLocalName>>,
    captured_local_bindings: BTreeMap<String, usize>,
    defer_capture_boundaries: Vec<usize>,
    pub(super) inferred_effects: Vec<EffectUse>,
    pub(super) inferred_return_type: Option<Type>,
    inferred_return_unknown_is_diagnosed: bool,
    pub(super) diagnostics: Vec<Diagnostic>,
    #[cfg(feature = "typing-oracle")]
    observations: Option<Box<crate::typing_oracle::observations::Body>>,
    #[cfg(feature = "typing-oracle")]
    observed_patterns: Option<Vec<(NodeId, crate::typing_oracle::observations::SelectedPattern)>>,
    pub(super) checked_call_types: crate::semantic_model::FunctionCallTypes,
    suppressed_diagnostic_indices: BTreeSet<usize>,
    defer_blocks: Vec<SourceSpan>,
    refined_match_domains: adt_and_match::RefinedMatchDomainCache,
    variant_diagnostics: &'a mut VariantDiagnosticInterner,
}

#[cfg(feature = "typing-oracle")]
impl FunctionChecker<'_> {
    pub(super) fn start_observation(
        &mut self,
        observations: crate::typing_oracle::observations::Body,
    ) {
        self.observations = Some(Box::new(observations));
    }

    pub(super) fn finish_observation(&mut self) -> crate::typing_oracle::observations::Body {
        let mut body = self.observations.take().expect("started observation");
        body.finish(&self.checked_call_types);
        for effect in &self.inferred_effects {
            body.effects
                .entry(effect.node_id)
                .or_default()
                .push(effect.effect.clone());
        }
        // Schema lookup distinguishes a selected declaration without a helper
        // from a missing target even when both share a diagnostic reason.
        // Retain it only for a final diagnostic at the same operation.
        let mut schema_failures = std::mem::take(&mut body.schema_selection_failures);
        // Keep the final refusal at its subject rather than inferring one
        // from an enclosing error or from a numeric value restriction.
        for diagnostic in &self.diagnostics {
            if !schema_failures.is_empty()
                && matches!(
                    diagnostic.id.as_str(),
                    "schema.decode_expression"
                        | "schema.encode_expression"
                        | "schema.validate_expression"
                )
                && diagnostic.severity == Severity::Error
                && let Some(id) = observed_diagnostic_node(diagnostic, "expr-")
                && let Some(reason) = schema_failures.remove(&id)
            {
                body.schema_selection_failures.insert(id, reason);
            }
            if let Some((id, namespace, reason)) = observed_blocked_selection(diagnostic) {
                body.blocked_selections
                    .entry(id)
                    .or_default()
                    .insert((namespace, reason));
            }
            if let Some((id, reason)) = observed_operation_selection_failure(diagnostic) {
                body.operation_selection_failures.insert(id, reason);
            }
            let literal_reason = match diagnostic.id.as_str() {
                "type.invalid_shift_count" => Some("shift_out_of_range"),
                "type.remainder_by_zero" => Some("zero_divisor"),
                _ => None,
            };
            if let Some(reason) = literal_reason
                && diagnostic.severity == Severity::Error
                && let Some(span) = &diagnostic.span
            {
                body.refused_literal_operands.push((reason, span.clone()));
            }
            let (constraint, subjects) = match diagnostic.id.as_str() {
                "type.mismatch" | "type.equality_function_operand" => {
                    ("operator_operand", &mut body.refused_operator_operands)
                }
                "type.pipeline_target" => ("pipeline_target", &mut body.refused_pipeline_targets),
                _ => continue,
            };
            if json_string_field_is(&diagnostic.details, "constraint", constraint)
                && let Some(id) = observed_diagnostic_node(diagnostic, "expr-")
            {
                subjects.insert(id);
            }
        }
        body.failed = self
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error);
        *body
    }
}

#[cfg(feature = "typing-oracle")]
fn observed_blocked_selection(
    diagnostic: &Diagnostic,
) -> Option<(u32, &'static str, &'static str)> {
    let reason = match diagnostic.id.as_str() {
        "name.unresolved" => "unresolved",
        "name.ambiguous" => "ambiguous",
        _ => return None,
    };
    let details = &diagnostic.details;
    if diagnostic.severity != Severity::Error
        || !json_string_field_is(details, "phase", "name")
        || !json_string_field_is(details, "resolution_status", reason)
    {
        return None;
    }
    let namespace = ["value", "call_target"]
        .into_iter()
        .find(|namespace| json_string_field_is(details, "namespace", namespace))?;
    Some((
        observed_diagnostic_node(diagnostic, "name-")?,
        namespace,
        reason,
    ))
}

#[cfg(feature = "typing-oracle")]
fn observed_operation_selection_failure(diagnostic: &Diagnostic) -> Option<(u32, &'static str)> {
    let reason = match diagnostic.id.as_str() {
        "effect.unknown" => "unknown_effect",
        "effect.unknown_operation" => "unknown_operation",
        "effect.private_companion_target" => "private_companion_target",
        _ => return None,
    };
    if diagnostic.severity != Severity::Error
        || !json_string_field_is(&diagnostic.details, "phase", "effect")
        || !json_string_field_is(&diagnostic.details, "boundary", "perform_expression")
    {
        return None;
    }
    Some((observed_diagnostic_node(diagnostic, "expr-")?, reason))
}

struct TransparentAliasGroup {
    feasible_type: Type,
    active_refinements: Vec<Type>,
    member_count: usize,
    pending_generic_call: Option<std::sync::Arc<name_and_declared_calls::PendingGenericCall>>,
}

struct BindingInferenceTransaction {
    start: usize,
    binding_count: usize,
    alias_group_count: usize,
}

// A block-local alias can change a group that outlives the alias itself.
// Journal each storage owner against its own transaction lifetime boundary.
enum BindingInferenceChange {
    Binding {
        index: usize,
        ty: Type,
    },
    AliasGroup {
        index: usize,
        feasible_type: Type,
    },
    PendingGenericCall {
        group: usize,
        pending: std::sync::Arc<name_and_declared_calls::PendingGenericCall>,
    },
    CompletedGenericCall {
        callee: NodeId,
    },
    #[cfg(feature = "typing-oracle")]
    SelectedPattern {
        node_id: NodeId,
        previous: Option<crate::typing_oracle::observations::SelectedPattern>,
    },
    PatternBinding {
        node_id: NodeId,
        previous: Option<crate::semantic_model::GroundType>,
    },
    CompletedExpression {
        node_id: NodeId,
        previous: Option<crate::semantic_model::GroundType>,
    },
    FloatOperator(NodeId),
    EqualityOperand {
        node_id: NodeId,
        previous: Option<crate::semantic_model::GroundType>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum StablePlaceKey {
    Root(usize),
    ModuleValue(ModuleValueIdentity),
    Field { base: usize, field: String },
}

enum StablePlaceFeasibleType {
    Root(Type),
    Field { base: usize, field: String },
}

pub(in crate::analysis) struct PatternBinding {
    name: String,
    ty: Type,
    node_id: NodeId,
    span: SourceSpan,
}

struct InvalidBindingRecovery {
    name: String,
    ty: Type,
}

struct OmittedLocalBinding {
    binding_index: usize,
    name: String,
    node_id: NodeId,
    span: SourceSpan,
    deferred_initializer_diagnostic: Option<usize>,
}

struct EffectBoundary {
    kind: &'static str,
    diagnostic_id: &'static str,
    subject: &'static str,
}

pub(super) struct DeferRestrictionDiagnostic {
    pub(super) id: &'static str,
    pub(super) message: String,
    pub(super) node_id: String,
    pub(super) span: SourceSpan,
    pub(super) reason: &'static str,
    pub(super) repair: &'static str,
    pub(super) repair_span: SourceSpan,
}

impl EffectBoundary {
    fn for_function(function: &Function) -> Option<Self> {
        if function.kind == FunctionKind::Test {
            return Some(Self {
                kind: "test_declaration",
                diagnostic_id: "effect.missing_test",
                subject: "test declaration",
            });
        }
        if function.visibility == Visibility::Public {
            return Some(Self {
                kind: "public_function",
                diagnostic_id: "effect.missing_public",
                subject: "public function",
            });
        }
        None
    }
}

#[derive(Clone, Copy)]
enum MatchDomain {
    Bool,
    Adt,
}

impl MatchDomain {
    pub(super) fn from_type(
        ty: &Type,
        environment: &TypeEnvironment,
        current_module: Option<&str>,
    ) -> Option<Self> {
        match ty {
            Type::Named { name, args, .. } if name == "Bool" && args.is_empty() => Some(Self::Bool),
            _ => environment
                .adts
                .descriptor_for_type_prefer_module(ty, current_module)
                .map(|_| Self::Adt),
        }
    }

    pub(super) fn cases(
        self,
        ty: &Type,
        environment: &TypeEnvironment,
        current_module: Option<&str>,
    ) -> Vec<String> {
        match self {
            Self::Bool => vec!["false".to_string(), "true".to_string()],
            Self::Adt => environment
                .adts
                .descriptor_for_type_prefer_module(ty, current_module)
                .into_iter()
                .flat_map(|descriptor| descriptor.variants.iter())
                .map(|variant| variant.coverage_case.clone())
                .collect(),
        }
    }
}

struct PatternCoverage {
    catches_all: bool,
    cases: Vec<String>,
}

fn match_pattern_coverage(
    pattern: &Pattern,
    domain: &MatchDomain,
    scrutinee_type: &Type,
    environment: &TypeEnvironment,
    current_module: Option<&str>,
    current_package: Option<&str>,
) -> PatternCoverage {
    match &pattern.kind {
        PatternKind::Wildcard | PatternKind::Binding(_) => PatternCoverage {
            catches_all: true,
            cases: Vec::new(),
        },
        PatternKind::BoolLiteral(value) if matches!(domain, MatchDomain::Bool) => PatternCoverage {
            catches_all: false,
            cases: vec![(if *value { "true" } else { "false" }).to_string()],
        },
        PatternKind::Constructor { name, .. } => {
            if invalid_qualified_constructor_pattern(name) {
                return PatternCoverage {
                    catches_all: false,
                    cases: Vec::new(),
                };
            }
            let case = match domain {
                MatchDomain::Adt => environment
                    .adts
                    .descriptor_for_type_prefer_module(scrutinee_type, current_module)
                    .and_then(|descriptor| {
                        let quarantined = environment
                            .quarantined_explicit_import_constructor_for_descriptor_in_owner(
                                name,
                                descriptor,
                                current_module,
                                current_package,
                            );
                        if invalid_qualified_constructor_base(name) && quarantined.is_none() {
                            return None;
                        }
                        environment
                            .adts
                            .constructor_for_descriptor(
                                name,
                                descriptor,
                                current_module,
                                &environment.uses,
                            )
                            .or(quarantined)
                            .map(|constructor| constructor.variant.coverage_case.clone())
                    }),
                MatchDomain::Bool => None,
            };
            PatternCoverage {
                catches_all: false,
                cases: case.into_iter().collect(),
            }
        }
        _ => PatternCoverage {
            catches_all: false,
            cases: Vec::new(),
        },
    }
}

fn quarantined_constructor_arity_diagnostic(
    expr: &Expr,
    constructor: AdtConstructor<'_>,
    actual_count: usize,
) -> Diagnostic {
    let expected_count = constructor.variant.payload_fields.len();
    let reason = match constructor.descriptor.type_name.as_str() {
        "Option" => "option_constructor_arity_mismatch",
        "Result" => "result_constructor_arity_mismatch",
        _ => "constructor_arity_mismatch",
    };
    Diagnostic::new(
        format!("core.{reason}"),
        Severity::Error,
        DiagnosticKind::Type,
        format!(
            "{} constructor expects {expected_count} argument, but got {actual_count}",
            constructor.descriptor.diagnostic_name
        ),
        Some(expr.span.clone()),
        JsonValue::object([
            ("phase", JsonValue::string("core_lowering")),
            ("node_id", JsonValue::string(expr.node_id.display("expr"))),
            ("reason", JsonValue::string(reason)),
            (
                "facts",
                JsonValue::object([
                    (
                        "expected_argument_count",
                        JsonValue::Number(expected_count as i64),
                    ),
                    (
                        "actual_argument_count",
                        JsonValue::Number(actual_count as i64),
                    ),
                ]),
            ),
        ]),
    )
}

fn declaration_types_are_quarantined(
    function: &Function,
    environment: &TypeEnvironment,
    annotation_owner_prevalidated: bool,
    type_parameter_context: &crate::types::TypeParameterIdentityContext<'_>,
) -> bool {
    if annotation_owner_prevalidated {
        let owner_paths_are_resolved = |paths: &[veln_ast::TypePathSegments]| {
            paths.iter().all(|path| {
                environment.annotation_type_path_is_resolved_in_owner(
                    &path.segments.join("::"),
                    path.type_argument_count,
                    function.module_name.as_deref(),
                    function.package_name.as_deref(),
                )
            })
        };
        return !owner_paths_are_resolved(&function.return_type_paths)
            || (function.kind == FunctionKind::Function
                && function
                    .params
                    .iter()
                    .any(|param| !owner_paths_are_resolved(&param.ty_paths)));
    }

    annotation_has_unavailable_refinement_identity_with_context(
        &function.return_type_refinements,
        &function.return_type_paths,
        function.module_name.as_deref(),
        environment,
        type_parameter_context,
    ) || (function.kind == FunctionKind::Function
        && function.params.iter().any(|param| {
            annotation_has_unavailable_refinement_identity_with_context(
                &param.ty_refinements,
                &param.ty_paths,
                function.module_name.as_deref(),
                environment,
                type_parameter_context,
            )
        }))
}

fn resolution_uses_for_function(
    function: &Function,
    environment: &TypeEnvironment,
) -> std::sync::Arc<[veln_ast::UseDecl]> {
    environment.resolution_uses_in_owner(
        function.module_name.as_deref(),
        function.package_name.as_deref(),
    )
}

impl<'a> FunctionChecker<'a> {
    pub(super) fn canonicalize_annotation(&self, ty: Type) -> Type {
        self.environment
            .canonicalize_type_annotation_in_owner_with_context(
                ty,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
                &self.type_parameter_context,
            )
    }

    pub(super) fn for_source_declaration(
        function: &'a Function,
        environment: &'a TypeEnvironment,
        variant_diagnostics: &'a mut VariantDiagnosticInterner,
    ) -> Self {
        Self::new(
            function,
            environment,
            function.kind == FunctionKind::Function,
            false,
            variant_diagnostics,
        )
    }

    pub(super) fn for_synthetic_declaration(
        function: &'a Function,
        environment: &'a TypeEnvironment,
        variant_diagnostics: &'a mut VariantDiagnosticInterner,
    ) -> Self {
        Self::new(
            function,
            environment,
            false,
            function.package_name.is_some(),
            variant_diagnostics,
        )
    }

    fn new(
        function: &'a Function,
        environment: &'a TypeEnvironment,
        supports_callsite_modifier: bool,
        annotation_owner_prevalidated: bool,
        variant_diagnostics: &'a mut VariantDiagnosticInterner,
    ) -> Self {
        let type_parameter_context =
            crate::types::TypeParameterIdentityContext::for_function(function);
        let declaration_types_are_quarantined = declaration_types_are_quarantined(
            function,
            environment,
            annotation_owner_prevalidated,
            &type_parameter_context,
        );
        let resolution_uses = resolution_uses_for_function(function, environment);
        Self {
            function,
            environment,
            resolution_uses,
            supports_callsite_modifier,
            annotation_owner_prevalidated,
            declaration_types_are_quarantined,
            type_parameter_context,
            bindings: Vec::new(),
            binding_inference_transactions: Vec::new(),
            retry_generic_arguments: true,
            lexical_numeric_shapes: Default::default(),
            rejected_call_applications: 0,
            value_provenance_required: false,
            cyclic_argument_replay: None,
            annotations_accepted: true,
            binding_inference_changes: Vec::new(),
            binding_positions: HashMap::new(),
            next_stable_record_root: 0,
            next_transparent_alias_group: 0,
            transparent_alias_groups: Vec::new(),
            transparent_alias_refinement_frames: Vec::new(),
            stable_place_keys: HashMap::new(),
            stable_place_origins: Vec::new(),
            stable_place_feasible_types: HashMap::new(),
            stable_place_refinements: HashMap::new(),
            stable_place_refinement_frames: Vec::new(),
            last_inferred_stable_place: None,
            invalid_binding_recoveries: Vec::new(),
            omitted_local_bindings: Vec::new(),
            local_names: BTreeMap::new(),
            local_name_scopes: Vec::new(),
            captured_local_bindings: BTreeMap::new(),
            defer_capture_boundaries: Vec::new(),
            inferred_effects: Vec::new(),
            inferred_return_type: None,
            inferred_return_unknown_is_diagnosed: false,
            diagnostics: Vec::new(),
            #[cfg(feature = "typing-oracle")]
            observations: None,
            #[cfg(feature = "typing-oracle")]
            observed_patterns: None,
            checked_call_types: Default::default(),
            suppressed_diagnostic_indices: BTreeSet::new(),
            defer_blocks: Vec::new(),
            refined_match_domains: adt_and_match::RefinedMatchDomainCache::default(),
            variant_diagnostics,
        }
    }

    pub(super) fn check_body(&mut self) {
        self.check_function_annotations();
        self.check_contracts();
        let function = self.function;
        for (index, line) in function.body.iter().enumerate() {
            self.check_body_line(index, line);
        }
        self.check_implicit_unit_return();
        self.check_omitted_local_inference_complete();
        self.check_private_inference_complete();
        self.check_effect_boundaries();
        self.remove_suppressed_diagnostics();
    }
}

impl Drop for FunctionChecker<'_> {
    fn drop(&mut self) {
        self.restore_stable_place_refinement_frames(0);
        self.restore_alias_refinement_frames(0);
        self.truncate_bindings(0);
        for _ in self.transparent_alias_groups.drain(..) {
            record_alias_group_released();
        }
        #[cfg(test)]
        stable_place_work::release_keys(&self.stable_place_keys);
    }
}

mod adt_and_match;
#[cfg(test)]
pub(crate) use adt_and_match::{
    RefinedMatchCoverageWork, RefinedMatchDiagnosticWork, reset_refined_match_coverage_work,
    reset_refined_match_diagnostic_work, take_refined_match_coverage_work,
    take_refined_match_diagnostic_work,
};
mod annotations_and_effects;
mod body_lines;
mod collections_and_operators;
mod contract_validation;
mod control_flow_results;
mod diagnostics_and_repairs;
mod hole_repair_candidates;
mod name_resolution_diagnostics;
mod shallow_types;
mod variant_mismatch_diagnostics;
pub(crate) use variant_mismatch_diagnostics::VariantDiagnosticInterner;
#[cfg(test)]
pub(crate) use variant_mismatch_diagnostics::{
    reset_retained_variant_diagnostic_key_variants, take_retained_variant_diagnostic_key_variants,
};
mod expression_effects;
mod name_and_declared_calls;
mod patterns_and_exhaustiveness;
#[cfg(test)]
pub(crate) use patterns_and_exhaustiveness::{
    ConstructorPatternScanWork, reset_constructor_pattern_scan_work,
    take_constructor_pattern_scan_work,
};
mod prelude_and_unresolved_calls;
mod recovery_helpers;
mod remainder_diagnostics;
use recovery_helpers::*;

mod binding_facts;
mod work_counters;
use work_counters::*;
#[cfg(test)]
pub(crate) use work_counters::{
    StablePlaceWork, TransparentAliasWork, reset_ordered_handler_effect_work,
    reset_stable_place_work, reset_transparent_alias_work, take_ordered_handler_effect_work,
    take_stable_place_work, take_transparent_alias_work,
};

use binding_facts::transparent_alias_presented_type;

mod numeric_shapes;
mod result_facts;

#[cfg(test)]
#[path = "../tests/generic_public_scheme_aliases/joint/private_effect_locals.rs"]
mod private_effect_locals;

#[cfg(test)]
mod call_observations;
#[cfg(test)]
pub(crate) use call_observations::with_call_type_observations;
