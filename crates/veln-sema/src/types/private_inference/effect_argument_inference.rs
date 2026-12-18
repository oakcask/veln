use super::*;
use crate::types::effect_call_resolution::EffectModuleValues;

// Full effect queries also need values, handlers and a function resolver. Early
// private-signature queries share only the nominal annotation declaration facts.
#[derive(Clone, Copy)]
pub(crate) struct EffectArgumentDeclarations<'a> {
    // The caller's lexical cleanup scope, not the invoked callback's scope.
    pub(crate) in_defer: bool,
    pub(crate) value_environment: &'a EffectModuleValues<'a>,
    pub(crate) functions: crate::types::effect_call_resolution::EffectFunctionResolver<'a>,
    pub(crate) effects: &'a [crate::types::signatures::EffectSignature],
    pub(crate) handlers: &'a [crate::types::signatures::HandlerSignature],
    pub(crate) companion_access_targets:
        &'a BTreeMap<String, crate::types::signatures::CompanionAccessTarget>,
}

pub(crate) struct CheckedEffectArgumentTypes {
    signatures: FunctionSignatureMap,
    returns: FunctionReturnMap,
    pub(in crate::types) numeric_syntax: crate::operator_rules::NumericSyntaxShapes,
}

impl CheckedEffectArgumentTypes {
    pub(crate) fn new<'a>(
        publications: impl IntoIterator<Item = crate::types::FunctionPublication<'a>>,
        explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) -> Self {
        let mut signatures = FunctionSignatureMap {
            effect_observations: None,
            body_return_reads: None,
            withheld_body_returns: Default::default(),
            cyclic_effect_arguments: explicit_calls.cyclic_effect_arguments.clone(),
            explicit_calls: explicit_calls.clone(),
            signatures: Default::default(),
        };
        let mut returns = FunctionReturnMap::new();
        for publication in publications {
            let function = match publication {
                crate::types::FunctionPublication::Accepted(signature) => signature.as_signature(),
                // Provisional private inference also needs incomplete declared
                // context. This is a recovery shape, not an accepted instance;
                // the shared explicit-call index retains only ground instances.
                crate::types::FunctionPublication::Recovery(declaration) => declaration,
            };
            #[cfg(test)]
            crate::types::effect_inference_counters::record_argument_signature_copies(1);
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                function.name.clone(),
            );
            returns.insert(key.clone(), function.return_type.clone());
            signatures.insert(key, function.clone());
        }
        Self {
            signatures,
            returns,
            numeric_syntax: Default::default(),
        }
    }

    pub(in crate::types) fn observe_effect_arguments(
        &mut self,
        observations: ArcEffectArgumentObservations,
    ) {
        self.signatures.effect_observations = Some(observations);
    }

    pub(in crate::types) fn observe_effect_argument(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        actual: &Type,
        module: Option<&str>,
        package: Option<&str>,
    ) {
        if let Some(observations) = &self.signatures.effect_observations {
            observations
                .lock()
                .unwrap()
                .record(expr, expected, actual, module, package);
        }
    }

    pub(in crate::types) fn effect_observations(
        &self,
    ) -> Option<&std::sync::Mutex<crate::types::call_query_facts::EffectArgumentObservations>> {
        self.signatures.effect_observations.as_deref()
    }

    pub(in crate::types) fn stop_observing_effect_arguments(&mut self) {
        self.signatures.effect_observations = None;
    }

    pub(in crate::types) fn update_call_facts(
        &mut self,
        calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    ) {
        self.signatures.cyclic_effect_arguments = calls.cyclic_effect_arguments.clone();
    }

    pub(crate) fn update_effects(&mut self, key: &FunctionKey, effects: &[String]) {
        if let Some(signature) = self.signatures.get_mut(key) {
            signature.effects = effects.to_vec();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_checked_effect_argument_type(
    expr: &Expr,
    expected: &Type,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    retry_generic_arguments: bool,
    effect_declarations: EffectArgumentDeclarations<'_>,
) -> Option<crate::call_resolution::generic::InstanceArgument> {
    let (outcome, failures) = infer_effect_argument(
        expr,
        Some(expected),
        current_module,
        current_package,
        uses,
        bindings,
        argument_types,
        adts,
        retry_generic_arguments,
        effect_declarations,
    );
    (failures == 0 && outcome.may_contribute && outcome.ty != Type::Unknown).then_some(
        crate::call_resolution::generic::InstanceArgument {
            ty: outcome.ty,
            accepted: outcome.accepted,
        },
    )
}

// Value provenance must survive the read-only effect visitor's Type boundary.
// The disposable query shares the private checker's lexical and owner facts;
// it publishes neither tentative bindings nor invocation admission.
pub(crate) struct EffectExpressionResultFacts {
    pub(crate) ty: Type,
    argument_refusal: ValueRefusal,
    recovery: crate::semantic_model::ResultRecovery,
    selected_constraints: Option<crate::semantic_model::ResultRecovery>,
}

impl EffectExpressionResultFacts {
    pub(crate) fn clean() -> Self {
        Self {
            ty: Type::Unknown,
            argument_refusal: ValueRefusal::None,
            recovery: Default::default(),
            selected_constraints: None,
        }
    }

    pub(crate) fn leaf(expr: &Expr) -> Option<Self> {
        super::expression_inference::infer_private_leaf_type(expr).map(|ty| Self {
            ty,
            argument_refusal: ValueRefusal::None,
            recovery: Default::default(),
            selected_constraints: None,
        })
    }

    pub(crate) fn for_local(ty: Type, binding: &Binding) -> Self {
        Self {
            ty,
            argument_refusal: binding.private_recovery_only.refusal()
                | binding
                    .private_selected_constraints
                    .as_ref()
                    .map_or(ValueRefusal::None, |fact| fact.refusal()),
            recovery: binding.private_recovery_only.clone(),
            selected_constraints: binding.private_selected_constraints.clone(),
        }
    }

    // A clean selected field, branch or tail is type evidence, not evidence
    // that every part of this argument can be evaluated.
    pub(crate) fn rejects_argument(&self) -> bool {
        self.argument_refusal != ValueRefusal::None
    }

    pub(crate) fn refuses_divisor_input(&self) -> bool {
        self.argument_refusal == ValueRefusal::ZeroDivisor
    }

    pub(crate) fn rejects_value(&self) -> bool {
        self.recovery.has_recovery()
            || self
                .selected_constraints
                .as_ref()
                .is_some_and(|fact| fact.has_recovery())
    }

    pub(crate) fn rejects_whole_value(&self) -> bool {
        self.recovery.is_whole()
            || self
                .selected_constraints
                .as_ref()
                .is_some_and(|fact| fact.is_whole())
    }

    pub(crate) fn apply_to_pattern(&self, pattern: &Pattern, bindings: &mut [Binding]) {
        apply_result_recovery_to_pattern(pattern, &self.recovery, bindings);
        apply_selected_constraints_to_pattern(
            pattern,
            self.selected_constraints.as_ref(),
            bindings,
        );
    }

    pub(crate) fn with_match_scope(self, scope: PrivateMatchScope) -> PrivateMatchScope {
        scope.with_result_facts(self.recovery, self.selected_constraints)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_effect_expression_result_facts(
    expr: &Expr,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    retry_generic_arguments: bool,
    effect_declarations: EffectArgumentDeclarations<'_>,
) -> EffectExpressionResultFacts {
    // Literal values have no selected/recovery dependencies. Do not clone a
    // lexical/defer environment merely to rediscover that conclusive fact.
    if let Some(facts) = EffectExpressionResultFacts::leaf(expr) {
        return facts;
    }
    // Complete monomorphic local reads already carry their value provenance.
    // Borrow the binding and its active read refinement; no completion or
    // function-value selection needs a disposable lexical environment here.
    if let ExprKind::NamePath { segments, .. } = &expr.kind
        && let [name] = segments.as_slice()
        && let Some(index) = bindings.visible_index(name)
        && bindings[index].generic_scheme.is_none()
        && !bindings[index].ty.contains_unknown()
        && empty_record_dictionary_context(&bindings[index].ty, expected).is_none()
    {
        let binding = &bindings[index];
        let ty = bindings.match_refinements.for_binding(index).map_or_else(
            || binding.ty.clone(),
            |fact| private_refinement_presentation(&binding.ty, fact),
        );
        let mut facts = EffectExpressionResultFacts::for_local(ty, binding);
        if facts.selected_constraints.is_none() {
            facts.selected_constraints = Some(facts.recovery.clone());
        }
        return facts;
    }
    let (outcome, _) = infer_effect_argument(
        expr,
        expected,
        current_module,
        current_package,
        uses,
        bindings,
        argument_types,
        adts,
        retry_generic_arguments,
        effect_declarations,
    );
    EffectExpressionResultFacts {
        argument_refusal: outcome.argument_refusal(),
        ty: outcome.ty,
        recovery: outcome.recovery_only,
        selected_constraints: outcome.selected_constraints,
    }
}

// Operator mode needs independent shape even from a rejected invocation. No
// acceptance, completion or failure counter escapes this copy of just the
// expression's referenced lexical bindings. Cached work stays in its arithmetic
// region and is never consumed by ordinary argument admission.
#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_effect_numeric_operand_shape(
    expr: &Expr,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    effect_declarations: EffectArgumentDeclarations<'_>,
    cache: Option<&mut Option<Box<NumericShapeCache>>>,
) -> Type {
    if let Some(ty) = argument_types
        .numeric_syntax
        .shape(expr, current_module, current_package)
    {
        return ty;
    }
    infer_numeric_operand_shape(
        expr,
        None,
        current_module,
        current_package,
        uses,
        referenced_private_bindings(expr, bindings),
        argument_types,
        adts,
        Some(effect_declarations),
        cache,
    )
}

// A lexical arithmetic region owns this disposable query state. It never
// escapes into ordinary admission. Every reused outcome is checked against its
// current lexical inputs, including incomplete monotypes and capture positions.
#[derive(Default)]
pub(crate) struct NumericShapeCache {
    independent: IndependentArgumentShapes,
    numeric: independent_shapes::NumericShapes,
}

// All numeric-mode queries use the same lexical inference, including schemes,
// propagation and preceding statements. Only the shape escapes; bindings,
// admission belong exclusively to this disposable query. Region-owned caches
// retain input-checked evidence only for subsequent disposable shape queries.
#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_numeric_operand_shape(
    expr: &Expr,
    type_parameters: Option<&crate::types::TypeParameterIdentityContext<'_>>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    mut bindings: PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    effect_declarations: Option<EffectArgumentDeclarations<'_>>,
    cache: Option<&mut Option<Box<NumericShapeCache>>>,
) -> Type {
    #[cfg(test)]
    crate::operator_rules::record_numeric_shape_work();
    let mut cache = cache.map(|cache| cache.get_or_insert_with(Default::default));
    let mut failures = 0;
    let mut context = PrivateSignatureInferContext {
        current_module,
        current_package,
        uses,
        type_parameters,
        bindings: &mut bindings,
        signatures_by_path: Some(&argument_types.signatures),
        returns_by_path: &argument_types.returns,
        adts,
        failures: &mut failures,
        expected_is_admitted: false,
        retry_generic_arguments: false,
        independent_shapes: Some(
            cache
                .as_mut()
                .map(|cache| std::mem::take(&mut cache.independent))
                .unwrap_or_default(),
        ),
        numeric_shapes: cache
            .as_mut()
            .map(|cache| std::mem::take(&mut cache.numeric))
            .unwrap_or_default(),
        numeric_shape_only: true,
        concurrency_shapes: Default::default(),
        effect_declarations: effect_declarations.as_ref(),
        accepted: true,
        divisor_refused: false,
        in_defer: effect_declarations.is_some_and(|d| d.in_defer),
    };
    // Detached stable leaves need no cross-query validity key or root cache.
    // Preserve their ordinary disposable inference path without preparing the
    // same captures again just to discard a cache at the end of this call.
    let Some(cache) = cache else {
        return context.infer_outcome(expr, None).ty;
    };
    cache.infer_and_retain(expr, &mut context)
}

impl NumericShapeCache {
    fn infer_and_retain(
        &mut self,
        expr: &Expr,
        context: &mut PrivateSignatureInferContext<'_, '_>,
    ) -> Type {
        // Both caches validate each node's projected lexical inputs, including
        // actual refinement facts. An unrelated root capture disappearing must
        // not discard compatible evidence for an overlapping prefix.
        let query = independent_shapes::prepare_numeric(expr, context);
        let ty = if let Some(ty) = query.cached() {
            ty
        } else {
            let ty = context.infer_outcome(expr, None).ty;
            query.retain(expr, context, &ty);
            ty
        };
        self.independent = context.independent_shapes.take().unwrap_or_default();
        self.numeric = std::mem::take(&mut context.numeric_shapes);
        ty
    }
}

#[allow(clippy::too_many_arguments)]
fn infer_effect_argument(
    expr: &Expr,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    retry_generic_arguments: bool,
    effect_declarations: EffectArgumentDeclarations<'_>,
) -> (PrivateExprInference, usize) {
    let mut bindings = referenced_private_bindings(expr, bindings);
    let mut failures = 0;
    let outcome = infer_private_signature_expr_type_with_expected_kind(
        expr,
        expected,
        current_module,
        current_package,
        uses,
        &mut bindings,
        Some(&argument_types.signatures),
        &argument_types.returns,
        adts,
        &mut failures,
        Some(&effect_declarations),
        false,
        retry_generic_arguments,
        false,
    );
    (outcome, failures)
}

// Reuse the private checker's argument acceptance and journal rather than
// cloning each argument's captures and losing completion between siblings.
// The caller keeps accepted captures for effect collection and lexical regions;
// failed or incomplete instances roll their tentative changes back here.
#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_checked_effect_call_instance(
    signature: &FunctionSignature,
    args: &[&Expr],
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    retry_generic_arguments: bool,
    effect_declarations: EffectArgumentDeclarations<'_>,
) -> Option<crate::call_resolution::generic::InstanceProgress> {
    let mut failures = 0;
    let type_parameters = bindings.caller_type_parameters();
    let mut context = PrivateSignatureInferContext {
        current_module,
        current_package,
        uses,
        type_parameters: type_parameters.as_deref(),
        bindings,
        signatures_by_path: Some(&argument_types.signatures),
        returns_by_path: &argument_types.returns,
        adts,
        failures: &mut failures,
        expected_is_admitted: false,
        retry_generic_arguments,
        independent_shapes: None,
        numeric_shapes: Default::default(),
        numeric_shape_only: false,
        concurrency_shapes: Default::default(),
        effect_declarations: Some(&effect_declarations),
        accepted: true,
        divisor_refused: false,
        in_defer: effect_declarations.in_defer,
    };
    call_inference::infer_private_ordinary_instance(signature, args, expected, &mut context).0
}

// Known ordinary parameters share the same lexical monotypes across siblings
// as inferred parameters. Return only accepted argument evidence; the caller
// validates assignability (including call-bound rows) before publishing captures.
#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_checked_effect_call_arguments(
    params: &[Type],
    variadic: Option<&Type>,
    row: Option<&str>,
    args: &[&Expr],
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    retry_generic_arguments: bool,
    effect_declarations: EffectArgumentDeclarations<'_>,
) -> Option<Vec<Type>> {
    with_checked_effect_arguments(
        current_module,
        current_package,
        uses,
        bindings,
        argument_types,
        adts,
        retry_generic_arguments,
        effect_declarations,
        |context| checked_argument_evidence(params, variadic, row, args, context),
    )
}

// A failed construction may still use its resolved declaration for effect
// recovery. Determine whether the refusal actually depends on a zero divisor,
// under the same ordered argument contexts and binding scope as construction.
#[allow(clippy::too_many_arguments)]
pub(crate) fn infer_effect_handler_divisor_refusal(
    params: &[Type],
    args: &[Expr],
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    retry_generic_arguments: bool,
    effect_declarations: EffectArgumentDeclarations<'_>,
) -> bool {
    let mut captures = capture_private_bindings(args, bindings);
    with_checked_effect_arguments(
        current_module,
        current_package,
        uses,
        &mut captures,
        argument_types,
        adts,
        retry_generic_arguments,
        effect_declarations,
        |context| {
            expression_inference::infer_private_declared_arguments(Some(params), args, context).1
                == ValueRefusal::ZeroDivisor
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn with_checked_effect_arguments<T>(
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    argument_types: &CheckedEffectArgumentTypes,
    adts: &AdtRegistry,
    retry_generic_arguments: bool,
    effect_declarations: EffectArgumentDeclarations<'_>,
    check: impl FnOnce(&mut PrivateSignatureInferContext<'_, '_>) -> T,
) -> T {
    let mut failures = 0;
    let type_parameters = bindings.caller_type_parameters();
    let mut context = PrivateSignatureInferContext {
        current_module,
        current_package,
        uses,
        type_parameters: type_parameters.as_deref(),
        bindings,
        signatures_by_path: Some(&argument_types.signatures),
        returns_by_path: &argument_types.returns,
        adts,
        failures: &mut failures,
        expected_is_admitted: false,
        retry_generic_arguments,
        independent_shapes: None,
        numeric_shapes: Default::default(),
        numeric_shape_only: false,
        concurrency_shapes: Default::default(),
        effect_declarations: Some(&effect_declarations),
        accepted: true,
        divisor_refused: false,
        in_defer: effect_declarations.in_defer,
    };
    check(&mut context)
}

fn checked_argument_evidence(
    params: &[Type],
    variadic: Option<&Type>,
    row: Option<&str>,
    args: &[&Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Vec<Type>> {
    let actuals = args
        .iter()
        .enumerate()
        .map(|(index, arg)| {
            let param = params.get(index).or(variadic)?;
            let masked = row.map(|row| crate::effect_rows::mask_call_bound_effect_row(param, row));
            let outcome = context.infer_outcome(arg, Some(masked.as_ref().unwrap_or(param)));
            (outcome.is_complete_argument()).then_some(outcome.ty)
        })
        .collect::<Option<Vec<_>>>()?;
    replay_checked_argument_evidence(params, variadic, row, args, actuals, context)
}

fn replay_checked_argument_evidence(
    params: &[Type],
    variadic: Option<&Type>,
    row: Option<&str>,
    args: &[&Expr],
    mut actuals: Vec<Type>,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Option<Vec<Type>> {
    if let Some(first) = args.first()
        && row.is_some()
        && context.signatures_by_path.is_some_and(|signatures| {
            !signatures.cyclic_effect_arguments.is_empty()
                || signatures.effect_observations.is_some()
        })
    {
        let mut comparisons = actuals
            .into_iter()
            .enumerate()
            .map(|(index, actual)| Some((params.get(index).or(variadic)?, actual)))
            .collect::<Option<Vec<_>>>()?;
        call_inference::replay_private_row_comparisons(first, row, &mut comparisons, context);
        actuals = comparisons.into_iter().map(|(_, actual)| actual).collect();
    }
    Some(actuals)
}

// Advance the lexical monotypes after one evaluated expression. Reuse the
// private checker's scoped inference and journal, without copying the binding
// environment. Recovery shapes and failed callback selections cannot commit
// completion for a subsequent effect query.
#[allow(clippy::too_many_arguments)]
pub(crate) fn complete_effect_expression_bindings(
    expr: &Expr,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    bindings: &mut PrivateBindings,
    argument_types: &std::cell::OnceCell<CheckedEffectArgumentTypes>,
    functions: &[FunctionSignature],
    explicit_calls: &std::sync::Arc<crate::call_resolution::generic::ExplicitCallTypes>,
    adts: &AdtRegistry,
    validate_completed: bool,
    effect_declarations: EffectArgumentDeclarations<'_>,
) -> bool {
    // The region visitor already checked these statements in source order.
    // An enclosing call validates their escaping constraints transactionally;
    // replaying each enclosing block here would repeatedly scan nested bodies.
    if matches!(
        expr.kind,
        ExprKind::Begin { .. } | ExprKind::BranchBody { .. }
    ) {
        return true;
    }
    fn needs_completion(expr: &Expr, bindings: &PrivateBindings) -> bool {
        if matches!(
            expr.kind,
            ExprKind::Begin { .. } | ExprKind::BranchBody { .. }
        ) {
            return false;
        }
        if let Some(index) = bindings.transparent_local_index(expr) {
            let binding = &bindings[index];
            return binding.generic_scheme.is_none() && monotype_needs_context(&binding.ty);
        }
        let mut found = false;
        expr.for_each_child(&mut |child| {
            if !found {
                found = needs_completion(child, bindings);
            }
        });
        found
    }
    // The usual complete-local path needs neither captures nor signature maps.
    if !validate_completed && !needs_completion(expr, bindings) {
        return true;
    }
    bindings.begin_inference_transaction();
    let argument_types = argument_types.get_or_init(|| {
        CheckedEffectArgumentTypes::new(
            functions
                .iter()
                .map(crate::types::FunctionPublication::from),
            explicit_calls,
        )
    });
    let mut failures = 0;
    let outcome = infer_private_signature_expr_type_with_expected_kind(
        expr,
        expected,
        current_module,
        current_package,
        uses,
        bindings,
        Some(&argument_types.signatures),
        &argument_types.returns,
        adts,
        &mut failures,
        Some(&effect_declarations),
        false,
        true,
        false,
    );
    if failures == 0
        && outcome.accepted
        && outcome.may_contribute
        && expected.is_none_or(|expected| {
            crate::type_relations::is_assignable_nested_with_registry(expected, &outcome.ty, adts)
        })
    {
        bindings.commit_inference_transaction();
        true
    } else {
        bindings.rollback_inference_transaction();
        false
    }
}
