use std::collections::{BTreeSet, HashMap};

use veln_ast::{BodyLine, Param};

use super::boundary::{
    duplicate_name_diagnostic, exact_width_binary_primitive_name,
    exact_width_schema_primitive_diagnostic, format_neutral_schema_encode_helper_diagnostic,
    lowercase_schema_primitive_position_diagnostic, type_contains_unknown,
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

pub(crate) struct FunctionBodyAnalysis {
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) state_call_types: HashMap<NodeId, Type>,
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
        state_call_types: std::mem::take(&mut checker.state_call_types),
    }
}

#[cfg(test)]
fn record_alias_group_created() {
    transparent_alias_work::group_created();
}

#[cfg(not(test))]
fn record_alias_group_created() {}

#[cfg(test)]
fn record_alias_group_released() {
    transparent_alias_work::group_released();
}

#[cfg(not(test))]
fn record_alias_group_released() {}

#[cfg(test)]
fn record_alias_member_retained() {
    transparent_alias_work::member_retained();
}

#[cfg(not(test))]
fn record_alias_member_retained() {}

#[cfg(test)]
fn record_alias_member_released() {
    transparent_alias_work::member_released();
}

#[cfg(not(test))]
fn record_alias_member_released() {}

#[cfg(test)]
fn record_alias_group_lookup() {
    transparent_alias_work::group_lookup();
}

#[cfg(not(test))]
fn record_alias_group_lookup() {}

#[cfg(test)]
fn record_alias_member_lookup() {
    transparent_alias_work::member_lookup();
}

#[cfg(not(test))]
fn record_alias_member_lookup() {}

#[cfg(test)]
fn record_alias_refinement_retained() {
    transparent_alias_work::refinement_retained();
}

#[cfg(not(test))]
fn record_alias_refinement_retained() {}

#[cfg(test)]
fn record_alias_refinement_released() {
    transparent_alias_work::refinement_released();
}

#[cfg(not(test))]
fn record_alias_refinement_released() {}

#[cfg(test)]
fn record_stable_place_root_created() {
    stable_place_work::root_created();
}

#[cfg(not(test))]
fn record_stable_place_root_created() {}

#[cfg(test)]
fn record_stable_place_key_created() {
    stable_place_work::key_created();
}

#[cfg(not(test))]
fn record_stable_place_key_created() {}

#[cfg(test)]
fn record_stable_place_key_lookup() {
    stable_place_work::key_lookup();
}

#[cfg(not(test))]
fn record_stable_place_key_lookup() {}

#[cfg(test)]
fn record_stable_place_segment_discovered() {
    stable_place_work::segment_discovered();
}

#[cfg(not(test))]
fn record_stable_place_segment_discovered() {}

#[cfg(test)]
fn clone_stable_place_feasible_type(ty: &Type) -> Type {
    let (cloned, nodes) = crate::semantic_model::measure_type_clone_nodes(|| ty.clone());
    stable_place_work::feasible_type_nodes_cloned(nodes);
    cloned
}

#[cfg(not(test))]
fn clone_stable_place_feasible_type(ty: &Type) -> Type {
    ty.clone()
}

#[cfg(test)]
fn record_stable_place_refinement_retained() {
    stable_place_work::refinement_retained();
}

#[cfg(not(test))]
fn record_stable_place_refinement_retained() {}

#[cfg(test)]
fn record_stable_place_refinement_released() {
    stable_place_work::refinement_released();
}

#[cfg(not(test))]
fn record_stable_place_refinement_released() {}

fn json_string_field_is(value: &JsonValue, field: &str, expected: &str) -> bool {
    matches!(
        value,
        JsonValue::Object(entries) if entries.iter().any(|(name, value)| {
            name == field && value.as_text() == Some(expected)
        })
    )
}

fn valid_value_binding_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
}

fn invalid_value_binding_name(name: &str) -> bool {
    !valid_value_binding_name(name)
}

fn type_contains_variant_refinement(ty: &Type) -> bool {
    match ty {
        Type::VariantRefinement { .. } => true,
        Type::Named { args, .. } => args.iter().any(type_contains_variant_refinement),
        Type::Record(fields) => fields
            .iter()
            .any(|(_, ty)| type_contains_variant_refinement(ty)),
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            params.iter().any(type_contains_variant_refinement)
                || variadic
                    .as_deref()
                    .is_some_and(type_contains_variant_refinement)
                || type_contains_variant_refinement(return_type)
        }
        Type::Unknown => false,
    }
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
        && !type_contains_unknown(expected)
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
    binding_inference_transactions: Vec<(usize, usize)>,
    binding_inference_changes: Vec<BindingInferenceChange>,
    binding_positions: HashMap<String, Vec<usize>>,
    next_stable_record_root: usize,
    next_transparent_alias_group: usize,
    transparent_alias_groups: Vec<TransparentAliasGroup>,
    transparent_alias_refinement_frames: Vec<usize>,
    stable_place_keys: HashMap<StablePlaceKey, usize>,
    stable_place_feasible_types: HashMap<usize, StablePlaceFeasibleType>,
    stable_place_refinements: HashMap<usize, Vec<Type>>,
    stable_place_refinement_frames: Vec<usize>,
    last_inferred_stable_place: Option<(NodeId, usize)>,
    invalid_binding_recoveries: Vec<InvalidBindingRecovery>,
    omitted_local_bindings: Vec<OmittedLocalBinding>,
    pub(super) local_names: BTreeMap<String, LocalNameDeclaration>,
    local_name_scopes: Vec<Vec<ScopedLocalName>>,
    captured_local_bindings: BTreeSet<String>,
    defer_capture_boundaries: Vec<usize>,
    pub(super) inferred_effects: Vec<EffectUse>,
    pub(super) inferred_return_type: Option<Type>,
    inferred_return_unknown_is_diagnosed: bool,
    pub(super) diagnostics: Vec<Diagnostic>,
    pub(super) state_call_types: HashMap<NodeId, Type>,
    suppressed_diagnostic_indices: BTreeSet<usize>,
    defer_blocks: Vec<SourceSpan>,
    refined_match_domains: adt_and_match::RefinedMatchDomainCache,
    variant_diagnostics: &'a mut VariantDiagnosticInterner,
}

struct TransparentAliasGroup {
    feasible_type: Type,
    active_refinements: Vec<Type>,
    member_count: usize,
}

struct BindingInferenceChange {
    binding_index: usize,
    binding_type: Type,
    alias_group: Option<(usize, Type)>,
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
            binding_inference_changes: Vec::new(),
            binding_positions: HashMap::new(),
            next_stable_record_root: 0,
            next_transparent_alias_group: 0,
            transparent_alias_groups: Vec::new(),
            transparent_alias_refinement_frames: Vec::new(),
            stable_place_keys: HashMap::new(),
            stable_place_feasible_types: HashMap::new(),
            stable_place_refinements: HashMap::new(),
            stable_place_refinement_frames: Vec::new(),
            last_inferred_stable_place: None,
            invalid_binding_recoveries: Vec::new(),
            omitted_local_bindings: Vec::new(),
            local_names: BTreeMap::new(),
            local_name_scopes: Vec::new(),
            captured_local_bindings: BTreeSet::new(),
            defer_capture_boundaries: Vec::new(),
            inferred_effects: Vec::new(),
            inferred_return_type: None,
            inferred_return_unknown_is_diagnosed: false,
            diagnostics: Vec::new(),
            state_call_types: HashMap::new(),
            suppressed_diagnostic_indices: BTreeSet::new(),
            defer_blocks: Vec::new(),
            refined_match_domains: adt_and_match::RefinedMatchDomainCache::default(),
            variant_diagnostics,
        }
    }

    pub(super) fn fresh_transparent_alias_group(&mut self, feasible_type: Type) -> Option<usize> {
        if !type_contains_unknown(&feasible_type)
            && self
                .environment
                .adts
                .descriptor_for_type_prefer_module(
                    &feasible_type,
                    self.function.module_name.as_deref(),
                )
                .is_none()
        {
            return None;
        }
        let group = self.next_transparent_alias_group;
        self.next_transparent_alias_group += 1;
        self.transparent_alias_groups.push(TransparentAliasGroup {
            feasible_type,
            active_refinements: Vec::new(),
            member_count: 0,
        });
        record_alias_group_created();
        Some(group)
    }

    pub(super) fn push_binding(&mut self, binding: Binding) {
        let mut binding = binding;
        if binding.stable_record_root.is_none() && matches!(binding.ty, Type::Record(_)) {
            binding.stable_record_root = Some(self.next_stable_record_root);
            self.next_stable_record_root += 1;
        }
        self.binding_positions
            .entry(binding.name.clone())
            .or_default()
            .push(self.bindings.len());
        if let Some(group) = binding.transparent_alias_group {
            self.transparent_alias_groups[group].member_count += 1;
            record_alias_member_retained();
        }
        self.bindings.push(binding);
    }

    pub(super) fn truncate_bindings(&mut self, len: usize) {
        for binding in &self.bindings[len..] {
            let positions = self
                .binding_positions
                .get_mut(&binding.name)
                .expect("binding position entry");
            positions.pop();
            if positions.is_empty() {
                self.binding_positions.remove(&binding.name);
            }
            if let Some(group) = binding.transparent_alias_group {
                self.transparent_alias_groups[group].member_count -= 1;
                record_alias_member_released();
            }
        }
        self.bindings.truncate(len);
        while self
            .transparent_alias_groups
            .last()
            .is_some_and(|group| group.member_count == 0 && group.active_refinements.is_empty())
        {
            self.transparent_alias_groups.pop();
            self.next_transparent_alias_group -= 1;
            record_alias_group_released();
        }
    }

    pub(super) fn visible_binding_index(&self, name: &str) -> Option<usize> {
        self.binding_positions
            .get(name)
            .and_then(|positions| positions.last().copied())
    }

    fn alias_group_type(&self, group: usize) -> &Type {
        record_alias_group_lookup();
        self.transparent_alias_groups[group]
            .active_refinements
            .last()
            .unwrap_or(&self.transparent_alias_groups[group].feasible_type)
    }

    pub(super) fn binding_type(&self, index: usize) -> Type {
        record_alias_member_lookup();
        let binding = &self.bindings[index];
        if let Some(place) = binding.stable_place
            && let Some(refinement) = self
                .stable_place_refinements
                .get(&place)
                .and_then(|refinements| refinements.last())
        {
            return transparent_alias_presented_type(&binding.ty, refinement);
        }
        binding.transparent_alias_group.map_or_else(
            || binding.ty.clone(),
            |group| {
                record_alias_group_lookup();
                let alias_group = &self.transparent_alias_groups[group];
                let mut persistent = binding.ty.clone();
                if is_assignable_with_registry(
                    &persistent,
                    &alias_group.feasible_type,
                    &self.environment.adts,
                ) {
                    adt::merge_type_holes(&mut persistent, &alias_group.feasible_type);
                }
                alias_group.active_refinements.last().map_or_else(
                    || persistent.clone(),
                    |refinement| transparent_alias_presented_type(&persistent, refinement),
                )
            },
        )
    }

    pub(super) fn effective_visible_bindings(&self) -> Vec<(usize, Type)> {
        self.bindings
            .iter()
            .enumerate()
            .filter(|(index, binding)| self.visible_binding_index(&binding.name) == Some(*index))
            .map(|(index, _)| (index, self.binding_type(index)))
            .collect()
    }

    pub(super) fn set_binding_type(&mut self, index: usize, ty: Type) {
        if self
            .binding_inference_transactions
            .last()
            .is_some_and(|(_, binding_count)| index < *binding_count)
        {
            let alias_group = self.bindings[index].transparent_alias_group.map(|group| {
                (
                    group,
                    self.transparent_alias_groups[group].feasible_type.clone(),
                )
            });
            self.binding_inference_changes.push(BindingInferenceChange {
                binding_index: index,
                binding_type: self.bindings[index].ty.clone(),
                alias_group,
            });
        }
        self.bindings[index].ty = ty.clone();
        if let Some(group) = self.bindings[index].transparent_alias_group {
            let feasible_type = &mut self.transparent_alias_groups[group].feasible_type;
            if is_assignable_with_registry(&ty, feasible_type, &self.environment.adts) {
                adt::merge_type_holes(feasible_type, &ty);
            }
        }
    }

    pub(super) fn begin_binding_inference_transaction(&mut self) {
        self.binding_inference_transactions
            .push((self.binding_inference_changes.len(), self.bindings.len()));
    }

    pub(super) fn commit_binding_inference_transaction(&mut self) {
        let (start, _) = self
            .binding_inference_transactions
            .pop()
            .expect("binding inference transaction");
        if let Some((_, parent_binding_count)) = self.binding_inference_transactions.last() {
            let changes = self.binding_inference_changes.split_off(start);
            self.binding_inference_changes.extend(
                changes
                    .into_iter()
                    .filter(|change| change.binding_index < *parent_binding_count),
            );
        } else {
            self.binding_inference_changes.clear();
        }
    }

    pub(super) fn rollback_binding_inference_transaction(&mut self) {
        let (start, _) = self
            .binding_inference_transactions
            .pop()
            .expect("binding inference transaction");
        let changes = self.binding_inference_changes.split_off(start);
        for change in changes.into_iter().rev() {
            self.bindings[change.binding_index].ty = change.binding_type;
            if let Some((group, feasible_type)) = change.alias_group {
                self.transparent_alias_groups[group].feasible_type = feasible_type;
            }
        }
    }

    pub(super) fn alias_group_match_type(&self, group: usize) -> Type {
        self.alias_group_type(group).clone()
    }

    pub(super) fn push_alias_group_refinement(&mut self, group: usize, refinement: Type) {
        self.transparent_alias_groups[group]
            .active_refinements
            .push(refinement);
        self.transparent_alias_refinement_frames.push(group);
        record_alias_refinement_retained();
    }

    pub(super) fn alias_refinement_frame_count(&self) -> usize {
        self.transparent_alias_refinement_frames.len()
    }

    pub(super) fn restore_alias_refinement_frames(&mut self, len: usize) {
        while self.transparent_alias_refinement_frames.len() > len {
            let group = self
                .transparent_alias_refinement_frames
                .pop()
                .expect("alias refinement frame");
            self.transparent_alias_groups[group]
                .active_refinements
                .pop()
                .expect("active alias refinement");
            record_alias_refinement_released();
        }
    }

    fn push_stable_place_refinement(&mut self, place: usize, refinement: Type) {
        self.stable_place_refinements
            .entry(place)
            .or_default()
            .push(refinement);
        self.stable_place_refinement_frames.push(place);
        record_stable_place_refinement_retained();
    }

    fn stable_place_refinement_frame_count(&self) -> usize {
        self.stable_place_refinement_frames.len()
    }

    fn restore_stable_place_refinement_frames(&mut self, len: usize) {
        while self.stable_place_refinement_frames.len() > len {
            let place = self
                .stable_place_refinement_frames
                .pop()
                .expect("stable place refinement frame");
            let refinements = self
                .stable_place_refinements
                .get_mut(&place)
                .expect("stable place refinements");
            refinements.pop().expect("active stable place refinement");
            record_stable_place_refinement_released();
            if refinements.is_empty() {
                self.stable_place_refinements.remove(&place);
            }
        }
    }

    fn intern_stable_place(&mut self, key: StablePlaceKey) -> usize {
        record_stable_place_key_lookup();
        if let Some(place) = self.stable_place_keys.get(&key) {
            return *place;
        }
        let is_root = matches!(
            key,
            StablePlaceKey::Root(_) | StablePlaceKey::ModuleValue(_)
        );
        let place = self.stable_place_keys.len();
        self.stable_place_keys.insert(key, place);
        if is_root {
            record_stable_place_root_created();
        } else {
            record_stable_place_key_created();
        }
        place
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

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TransparentAliasWork {
    pub(crate) group_lookups: usize,
    pub(crate) member_lookups: usize,
    pub(crate) groups_created: usize,
    pub(crate) peak_retained_groups: usize,
    pub(crate) peak_retained_members: usize,
    pub(crate) peak_active_refinements: usize,
    pub(crate) retained_groups: usize,
    pub(crate) retained_members: usize,
    pub(crate) active_refinements: usize,
}

#[cfg(test)]
pub(crate) fn reset_transparent_alias_work() {
    transparent_alias_work::reset();
}

#[cfg(test)]
pub(crate) fn take_transparent_alias_work() -> TransparentAliasWork {
    transparent_alias_work::take()
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StablePlaceWork {
    pub(crate) key_lookups: usize,
    pub(crate) segments_discovered: usize,
    pub(crate) roots_created: usize,
    pub(crate) keys_created: usize,
    pub(crate) feasible_type_clone_nodes: usize,
    pub(crate) peak_retained_roots: usize,
    pub(crate) peak_retained_keys: usize,
    pub(crate) peak_active_refinements: usize,
    pub(crate) peak_active_frames: usize,
    pub(crate) retained_roots: usize,
    pub(crate) retained_keys: usize,
    pub(crate) active_refinements: usize,
    pub(crate) active_frames: usize,
}

#[cfg(test)]
thread_local! {
    static ORDERED_HANDLER_EFFECT_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_ordered_handler_effect_work() {
    ORDERED_HANDLER_EFFECT_WORK.set(0);
}

#[cfg(test)]
pub(crate) fn take_ordered_handler_effect_work() -> usize {
    ORDERED_HANDLER_EFFECT_WORK.replace(0)
}

#[cfg(test)]
fn record_ordered_handler_effect_work() {
    ORDERED_HANDLER_EFFECT_WORK.set(ORDERED_HANDLER_EFFECT_WORK.get() + 1);
}

#[cfg(not(test))]
fn record_ordered_handler_effect_work() {}

#[cfg(test)]
pub(crate) fn reset_stable_place_work() {
    stable_place_work::reset();
}

#[cfg(test)]
pub(crate) fn take_stable_place_work() -> StablePlaceWork {
    stable_place_work::take()
}

#[cfg(test)]
mod transparent_alias_work {
    use super::TransparentAliasWork;
    use std::cell::Cell;

    thread_local! {
        static WORK: Cell<TransparentAliasWork> = Cell::new(TransparentAliasWork::default());
    }

    fn update(f: impl FnOnce(&mut TransparentAliasWork)) {
        WORK.set({
            let mut work = WORK.get();
            f(&mut work);
            work
        });
    }

    pub(super) fn reset() {
        WORK.set(TransparentAliasWork::default());
    }

    pub(super) fn take() -> TransparentAliasWork {
        WORK.replace(TransparentAliasWork::default())
    }

    pub(super) fn group_created() {
        update(|work| {
            work.groups_created += 1;
            work.retained_groups += 1;
            work.peak_retained_groups = work.peak_retained_groups.max(work.retained_groups);
        });
    }

    pub(super) fn group_released() {
        update(|work| work.retained_groups -= 1);
    }

    pub(super) fn member_retained() {
        update(|work| {
            work.retained_members += 1;
            work.peak_retained_members = work.peak_retained_members.max(work.retained_members);
        });
    }

    pub(super) fn member_released() {
        update(|work| work.retained_members -= 1);
    }

    pub(super) fn group_lookup() {
        update(|work| work.group_lookups += 1);
    }

    pub(super) fn member_lookup() {
        update(|work| work.member_lookups += 1);
    }

    pub(super) fn refinement_retained() {
        update(|work| {
            work.active_refinements += 1;
            work.peak_active_refinements =
                work.peak_active_refinements.max(work.active_refinements);
        });
    }

    pub(super) fn refinement_released() {
        update(|work| work.active_refinements -= 1);
    }
}

#[cfg(test)]
mod stable_place_work {
    use super::{StablePlaceKey, StablePlaceWork};
    use std::cell::Cell;
    use std::collections::HashMap;

    thread_local! {
        static WORK: Cell<StablePlaceWork> = Cell::new(StablePlaceWork::default());
    }

    fn update(f: impl FnOnce(&mut StablePlaceWork)) {
        WORK.set({
            let mut work = WORK.get();
            f(&mut work);
            work
        });
    }

    pub(super) fn reset() {
        WORK.set(StablePlaceWork::default());
    }

    pub(super) fn take() -> StablePlaceWork {
        WORK.replace(StablePlaceWork::default())
    }

    pub(super) fn root_created() {
        update(|work| {
            work.roots_created += 1;
            work.retained_roots += 1;
            work.peak_retained_roots = work.peak_retained_roots.max(work.retained_roots);
        });
    }

    pub(super) fn key_created() {
        update(|work| {
            work.keys_created += 1;
            work.retained_keys += 1;
            work.peak_retained_keys = work.peak_retained_keys.max(work.retained_keys);
        });
    }

    pub(super) fn key_lookup() {
        update(|work| work.key_lookups += 1);
    }

    pub(super) fn segment_discovered() {
        update(|work| work.segments_discovered += 1);
    }

    pub(super) fn feasible_type_nodes_cloned(nodes: usize) {
        update(|work| work.feasible_type_clone_nodes += nodes);
    }

    pub(super) fn refinement_retained() {
        update(|work| {
            work.active_refinements += 1;
            work.active_frames += 1;
            work.peak_active_refinements =
                work.peak_active_refinements.max(work.active_refinements);
            work.peak_active_frames = work.peak_active_frames.max(work.active_frames);
        });
    }

    pub(super) fn refinement_released() {
        update(|work| {
            work.active_refinements -= 1;
            work.active_frames -= 1;
        });
    }

    pub(super) fn release_keys(keys: &HashMap<StablePlaceKey, usize>) {
        let roots = keys
            .keys()
            .filter(|key| {
                matches!(
                    key,
                    StablePlaceKey::Root(_) | StablePlaceKey::ModuleValue(_)
                )
            })
            .count();
        let fields = keys.len() - roots;
        update(|work| {
            work.retained_roots -= roots;
            work.retained_keys -= fields;
        });
    }
}

fn transparent_alias_presented_type(presentation: &Type, fact: &Type) -> Type {
    let Type::VariantRefinement {
        identity: fact_identity,
        args: fact_args,
        variants: fact_variants,
        ..
    } = fact
    else {
        return presentation.clone();
    };
    match presentation {
        Type::Named {
            name,
            identity,
            args,
        } if identity == fact_identity && args == fact_args => {
            Type::resolved_variant_refinement_shared(
                name.clone(),
                identity.clone(),
                args.to_vec(),
                std::sync::Arc::clone(fact_variants),
            )
        }
        Type::VariantRefinement {
            name,
            identity,
            args,
            variants,
            ..
        } if identity == fact_identity && args == fact_args => {
            if variants.len() <= fact_variants.len() {
                return presentation.clone();
            }
            Type::resolved_variant_refinement_shared(
                name.clone(),
                identity.clone(),
                args.to_vec(),
                std::sync::Arc::clone(fact_variants),
            )
        }
        _ => presentation.clone(),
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
pub(crate) use diagnostics_and_repairs::VariantDiagnosticInterner;
#[cfg(test)]
pub(crate) use diagnostics_and_repairs::{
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
