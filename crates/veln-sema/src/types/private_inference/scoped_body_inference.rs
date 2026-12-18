use super::*;
use crate::types::TypeParameterIdentityContext;

pub(crate) fn private_tail_can_use_expected(
    function: &Function,
    expected: &Type,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    let Some(BodyLineKind::Expr { expr }) = function.body.last().map(|line| &line.kind) else {
        return false;
    };
    tail_expr_can_use_expected(
        expr,
        expected,
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        uses,
        adts,
    )
}

pub(crate) fn tail_expr_can_use_expected(
    expr: &Expr,
    expected: &Type,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    match &expr.kind {
        ExprKind::List(_) => expected.vec_part().is_some(),
        ExprKind::Dict(_) => expected.dict_parts().is_some(),
        ExprKind::Record(fields) => record_tail_can_use_expected(fields, expected),
        ExprKind::NamePath { segments, .. } => nullary_constructor_tail_can_use_expected(
            segments,
            expected,
            current_module,
            uses,
            adts,
        ),
        ExprKind::Call { callee, .. } => constructor_tail_can_use_expected(
            callee,
            expected,
            current_module,
            current_package,
            uses,
            adts,
        ),
        ExprKind::Match { arms, .. } => arms.iter().all(|arm| {
            tail_expr_can_use_expected(
                &arm.expr,
                expected,
                current_module,
                current_package,
                uses,
                adts,
            )
        }),
        ExprKind::If {
            then_branch,
            else_if_branches,
            else_branch,
            ..
        } => {
            else_branch.is_some()
                && std::iter::once(then_branch.as_ref())
                    .chain(else_if_branches.iter().map(|branch| &branch.expr))
                    .chain(else_branch.as_deref())
                    .all(|branch| {
                        tail_expr_can_use_expected(
                            branch,
                            expected,
                            current_module,
                            current_package,
                            uses,
                            adts,
                        )
                    })
        }
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => matches!(
            body.last().map(|line| &line.kind),
            Some(BodyLineKind::Expr { expr })
                if tail_expr_can_use_expected(expr, expected, current_module, current_package, uses, adts)
        ),
        _ => false,
    }
}

fn nullary_constructor_tail_can_use_expected(
    segments: &[String],
    expected: &Type,
    current_module: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    if segments.len() == 1
        && adts
            .descriptor_for_type_prefer_module(expected, current_module)
            .and_then(|descriptor| {
                adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
            })
            .is_some_and(|constructor| constructor.variant.payload_fields.is_empty())
    {
        return true;
    }
    match adts.nullary_constructor(segments, current_module, uses) {
        ConstructorLookup::Found(constructor) => {
            unification::adt_args(expected, constructor.descriptor).is_some()
        }
        ConstructorLookup::Ambiguous => adts
            .descriptor_for_type_prefer_module(expected, current_module)
            .and_then(|descriptor| {
                adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
            })
            .is_some_and(|constructor| constructor.variant.payload_fields.is_empty()),
        ConstructorLookup::Missing => false,
    }
}

fn record_tail_can_use_expected(fields: &[RecordField], expected: &Type) -> bool {
    if fields.is_empty() {
        return expected.dict_parts().is_some();
    }
    fields
        .iter()
        .all(|field| expected.record_field(&field.name).is_some())
}

fn constructor_tail_can_use_expected(
    callee: &Expr,
    expected: &Type,
    current_module: Option<&str>,
    _current_package: Option<&str>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return false;
    };
    if segments.len() == 1
        && adts
            .descriptor_for_type_prefer_module(expected, current_module)
            .and_then(|descriptor| {
                adts.constructor_for_descriptor(segments, descriptor, current_module, uses)
            })
            .is_some_and(|constructor| !constructor.variant.payload_fields.is_empty())
    {
        return true;
    }
    matches!(
        adts.constructor(segments, current_module, uses),
        ConstructorLookup::Found(constructor)
            if unification::adt_args(expected, constructor.descriptor).is_some()
    )
}

pub(super) struct PrivateTailEvidence {
    pub(super) ty: Type,
    pub(super) refusal: ValueRefusal,
    pub(super) prerequisites: BodyTailPrerequisites,
    pub(super) awaiting_private_return: bool,
}

pub(super) fn infer_private_function_tail_evidence(
    function: &veln_ast::Function,
    uses: &[UseDecl],
    signatures_by_path: &FunctionSignatureMap,
    returns_by_path: &BTreeMap<FunctionKey, Type>,
    adts: &AdtRegistry,
) -> PrivateTailEvidence {
    #[cfg(test)]
    private_inference_counters::record_body_return_scan();

    let mut bindings = private_function_body_bindings(function, signatures_by_path);
    let mut failures = 0;
    let type_parameters = TypeParameterIdentityContext::for_function(function);
    let (outcome, prerequisites) = infer_private_body_type(
        &function.body,
        None,
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        uses,
        (!function.type_binders.is_empty()).then_some(&type_parameters),
        &mut bindings,
        Some(signatures_by_path),
        returns_by_path,
        adts,
        &mut failures,
    );
    // A selected rejected value cannot determine the private return either.
    // Do not substitute body-wide admission here: independent clean tails can
    // still contribute despite a rejected statement elsewhere in the body.
    let refusal = outcome.value_refusal();
    let ty = if refusal == ValueRefusal::None
        && (!prerequisites.waits_for_return
            || (outcome.awaiting_private_return && outcome.may_contribute))
    {
        outcome.ty
    } else {
        Type::Unknown
    };
    PrivateTailEvidence {
        ty,
        refusal,
        prerequisites,
        // Only recheck a type that depends on settling the wait. A discarded
        // pending statement does not make an independently typed tail provisional.
        awaiting_private_return: prerequisites.waits_for_return && outcome.awaiting_private_return,
    }
}

#[allow(clippy::too_many_arguments)]
fn infer_private_body_type(
    body: &[BodyLine],
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    type_parameters: Option<&TypeParameterIdentityContext<'_>>,
    bindings: &mut PrivateBindings,
    signatures_by_path: Option<&FunctionSignatureMap>,
    returns_by_path: &BTreeMap<FunctionKey, Type>,
    adts: &AdtRegistry,
    failures: &mut usize,
) -> (PrivateExprInference, BodyTailPrerequisites) {
    let mut context = PrivateSignatureInferContext {
        current_module,
        current_package,
        uses,
        type_parameters,
        bindings,
        signatures_by_path,
        returns_by_path,
        adts,
        failures,
        expected_is_admitted: false,
        retry_generic_arguments: true,
        independent_shapes: None,
        numeric_shapes: Default::default(),
        numeric_shape_only: false,
        concurrency_shapes: Default::default(),
        effect_declarations: None,
        accepted: true,
        divisor_refused: false,
        in_defer: false,
    };
    infer_private_body_lines(body, expected, &mut context)
}

#[derive(Clone, Copy)]
pub(super) struct BodyTailPrerequisites {
    pub(super) waits_for_return: bool,
    // A candidate justified by a pending tail also needs the preceding
    // evaluation to recheck. This is not refusal of the selected tail value.
    pub(super) refused_prefix: bool,
}

pub(super) fn infer_private_body_lines(
    body: &[BodyLine],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (PrivateExprInference, BodyTailPrerequisites) {
    let binding_count = context.bindings.len();
    let mut tail = PrivateExprInference::successful(Type::unit());
    let mut body_may_contribute = true;
    let mut refused_prefix = false;
    let mut evaluations = RequiredInputs::new(context);
    for (index, line) in body.iter().enumerate() {
        let is_tail = index + 1 == body.len();
        let (line_tail, line_may_contribute) =
            if is_tail && let BodyLineKind::Expr { expr } = &line.kind {
                (infer_private_body_tail(expr, expected, context), true)
            } else {
                // A statement's unit result does not depend on its initializer
                // or deferred body, but later value tests need its evaluation.
                let result = infer_private_statement(line, context);
                refused_prefix |= result.0.divisor_refused;
                result
            };
        evaluations.observe(&line_tail);
        tail = line_tail;
        body_may_contribute &= line_may_contribute;
    }
    // A normal tail cannot certify a body whose new monotypes never completed.
    // Wait until all same-scope uses have run; captures belong to the enclosing
    // scope and retained schemes do not require monomorphic completion.
    context.accepted &= context.bindings[binding_count..]
        .iter()
        .all(|binding| binding.generic_scheme.is_some() || !binding.ty.contains_unknown());
    // Capture the tail value's own evidence before combining body admission.
    // A rejected preceding statement neither certifies that computation nor
    // poisons an independent clean tail; negative tail provenance also survives.
    if tail.selected_constraints.is_none() && tail.accepted && tail.may_contribute {
        tail.selected_constraints = Some(tail.recovery_only.clone());
    }
    tail.may_contribute &= body_may_contribute;
    tail.accepted &= context.accepted;
    tail.divisor_refused |= refused_prefix;
    if refused_prefix {
        tail.selection_prefix_refusal =
            crate::semantic_model::ResultRecovery::whole(ValueRefusal::ZeroDivisor);
    }
    let tail_pending = tail.awaiting_private_return;
    tail.awaiting_private_return = evaluations.can_wait(context);
    tail.pending_types_checked &= evaluations.type_checks_passed();
    (
        tail,
        BodyTailPrerequisites {
            waits_for_return: tail_pending,
            refused_prefix,
        },
    )
}

fn infer_private_body_tail(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    if context.expected_is_admitted
        && let Some(expected) = expected
    {
        // Project context after previous branch locals have been inferred.
        let projected = crate::aggregate_type_join::expression_admitted_context(
            expr,
            expected,
            context.adts,
            context.current_module,
            context.uses,
            &|name| context.projection_local_context(name),
        );
        return context.infer_admitted_outcome(expr, &projected);
    }
    // The tail inherits the enclosing query's probe budget. Reopening it
    // here would multiply nested subtree checks.
    context.infer_outcome(expr, expected)
}

fn infer_private_statement(
    line: &BodyLine,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (PrivateExprInference, bool) {
    match &line.kind {
        BodyLineKind::Let {
            pattern,
            annotation,
            expr,
            ..
        } => infer_private_let_line(line, pattern, annotation.as_deref(), expr, context),
        BodyLineKind::Expr { expr } => (context.infer_outcome(expr, None), true),
        BodyLineKind::Defer { body, .. } => {
            context.bindings.prepare_defer_body(body);
            context.bindings.begin_defer_capture();
            let in_defer = std::mem::replace(&mut context.in_defer, true);
            let expected_is_admitted = std::mem::replace(&mut context.expected_is_admitted, false);
            // Earlier statements can be pending without rejecting this defer.
            // Check its body locally, then combine evaluation with the prefix.
            let prefix_accepted = std::mem::replace(&mut context.accepted, true);
            let prefix_refused = std::mem::take(&mut context.divisor_refused);
            // Like the body checker, infer without context, then require Unit.
            let deferred = context.infer_body_outcome(body, None);
            context.bindings.end_defer_capture();
            let compatible = deferred.ty == Type::Unknown
                || crate::type_relations::is_assignable_with_registry(
                    &Type::unit(),
                    &deferred.ty,
                    context.adts,
                );
            let valid = !in_defer && compatible;
            let accepted = valid && deferred.accepted;
            context.accepted = prefix_accepted && accepted;
            context.divisor_refused = prefix_refused || deferred.divisor_refused;
            context.expected_is_admitted = expected_is_admitted;
            context.in_defer = in_defer;
            (
                PrivateExprInference {
                    accepted,
                    awaiting_private_return: valid && deferred.awaiting_private_return,
                    pending_types_checked: deferred.type_checks_passed(),
                    divisor_refused: deferred.divisor_refused,
                    ..PrivateExprInference::successful(Type::unit())
                },
                true,
            )
        }
    }
}

fn infer_private_let_line(
    line: &BodyLine,
    pattern: &Pattern,
    annotation: Option<&str>,
    expr: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (PrivateExprInference, bool) {
    let (alias_source, refinement_source) = private_let_alias_sources(pattern, expr, context);
    let failures_before = *context.failures;
    let annotation_type =
        annotation.map(|annotation| infer_private_local_annotation(line, annotation, context));
    let scheme = (annotation.is_none() && matches!(pattern.kind, PatternKind::Binding(_)))
        .then(|| {
            private_transparent_generic_scheme(
                expr,
                context.bindings,
                context.current_module,
                context.current_package,
                context.uses,
                context.signatures_by_path,
            )
        })
        .flatten();
    let (initializer, may_contribute) = if let Some(scheme) = &scheme {
        // Retaining a scheme is not monotype selection. Bypass the value
        // query so an inert transparent alias does not reject its block.
        (PrivateExprInference::successful(scheme.ty()), true)
    } else {
        infer_private_let_initializer(
            expr,
            annotation_type,
            matches!(pattern.kind, PatternKind::Binding(_)),
            context,
        )
    };
    let count = context.bindings.len();
    let (accepted, awaiting_private_return) =
        bind_private_let_pattern(pattern, &initializer, context);
    if context.bindings.len() > count {
        context.bindings.link_monotype_alias(count, alias_source);
        // Like the body checker, inherit identity only from a reliable direct
        // lexical alias. Computed initializers and field reads are new values.
        if initializer.accepted
            && *context.failures == failures_before
            && let Some(place) = refinement_source
        {
            context.bindings.link_match_refinement_alias(count, place);
        }
    }
    if let Some(binding) = context.bindings.get_mut(count) {
        binding.generic_scheme = scheme;
    }
    (
        PrivateExprInference {
            accepted,
            divisor_refused: initializer.divisor_refused,
            awaiting_private_return,
            pending_types_checked: initializer.type_checks_passed(),
            ..PrivateExprInference::successful(Type::unit())
        },
        may_contribute,
    )
}

// Bind the pattern's recovery shape without losing the initializer evidence
// that later local reads need to decide whether the value is available.
fn bind_private_let_pattern(
    pattern: &Pattern,
    initializer: &PrivateExprInference,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (bool, bool) {
    let ty = &initializer.ty;
    let pattern_accepted = private_let_pattern_accepted(
        pattern,
        ty,
        context.bindings,
        context.current_module,
        context.uses,
        context.adts,
    );
    let accepted = initializer.accepted && pattern_accepted;
    context.accepted &= accepted;
    let count = context.bindings.len();
    if pattern_accepted {
        collect_typed_let_pattern_bindings(
            pattern,
            ty,
            context.current_module,
            context.uses,
            context.adts,
            context.bindings,
        );
    } else {
        // Keep the recovery shape without admitting the declaration.
        collect_pattern_bindings(pattern, ty, context.bindings);
    }
    let bindings = &mut context.bindings[count..];
    apply_result_recovery_to_pattern(pattern, Some(ty), &initializer.recovery_only, bindings);
    let awaiting_private_return = pattern_accepted && initializer.awaiting_private_return;
    if awaiting_private_return {
        // An empty selected path is positive evidence here, not the absence
        // of provenance. Preserve it even for a scalar initializer.
        let constraints = initializer.signature_constraint_recovery();
        crate::semantic_model::apply_result_paths_to_pattern(
            pattern,
            Some(ty),
            &constraints,
            bindings,
            |binding, fact| {
                binding.awaiting_private_return = true;
                binding.private_selected_constraints = Some(fact.clone());
            },
        );
    } else {
        apply_selected_constraints_to_pattern(
            pattern,
            Some(ty),
            initializer.selected_constraints.as_ref(),
            bindings,
        );
    }
    apply_selection_prefix_refusal_to_pattern(
        pattern,
        Some(ty),
        &initializer.selection_prefix_for_binding(),
        bindings,
    );
    (accepted, awaiting_private_return)
}

fn infer_private_local_annotation(
    line: &BodyLine,
    annotation: &str,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let parsed = crate::type_syntax::parse_type_annotation(annotation);
    // Prior semantic validation survives even when canonicalization yields
    // a useful recovery type and no diagnostic is emitted by this query.
    let accepted = context.signatures_by_path.and_then(|signatures| {
        signatures.explicit_calls.local_annotation_accepted(
            &line.span,
            context.current_module,
            context.current_package,
        )
    });
    context.accepted &= parsed.is_ok() && accepted.unwrap_or(true);
    context.canonicalize_annotation_type(parsed.unwrap_or(Type::Unknown))
}

// Capture alias identities before checking the initializer or publishing locals.
// Only direct lexical aliases and qualified module roots share a read place.
fn private_let_alias_sources(
    pattern: &Pattern,
    expr: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (Option<usize>, Option<usize>) {
    let alias_source = matches!(pattern.kind, PatternKind::Binding(_))
        .then(|| context.bindings.transparent_local_index(expr))
        .flatten();
    context.bindings.match_refinements.prepare_module_root(
        expr,
        context
            .effect_declarations
            .map(|declarations| declarations.value_environment),
        context.current_module,
        context.current_package,
    );
    let module_alias = (matches!(pattern.kind, PatternKind::Binding(_))
        && matches!(&expr.kind, ExprKind::NamePath { segments, .. } if segments.len() > 1))
    .then(|| context.bindings.match_refinements.stable_place(expr))
    .flatten();
    let refinement_source = alias_source
        .filter(|&source| context.bindings[source].generic_scheme.is_none())
        .map(|source| context.bindings.match_refinements.binding_place(source))
        .or(module_alias);
    (alias_source, refinement_source)
}

fn infer_private_let_initializer(
    expr: &Expr,
    annotation_type: Option<Type>,
    single_binding: bool,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (PrivateExprInference, bool) {
    match annotation_type {
        Some(annotation_type) => {
            // A call can admit its arguments before its fixed result is
            // compared with this annotation. Keep completion tentative through
            // that comparison, including inside disposable numeric snapshots.
            context.bindings.begin_inference_transaction();
            let mut actual = context.infer_outcome(expr, Some(&annotation_type));
            let may_contribute = crate::type_relations::is_assignable_nested_with_registry(
                &annotation_type,
                &actual.ty,
                context.adts,
            );
            if !may_contribute {
                *context.failures += 1;
            }
            let accepted = may_contribute && actual.accepted;
            if may_contribute && actual.type_checks_passed() {
                // A pending initializer can complete scratch types for later
                // statements in this body-return scan, not admit evaluation.
                context.bindings.commit_inference_transaction();
            } else {
                context.bindings.rollback_inference_transaction();
            }
            // Keep the written type separate from any value whose
            // initializer was established to be recovery only.
            let selected = if actual
                .selected_constraints
                .as_ref()
                .is_some_and(|fact| fact.is_whole())
                || (actual.selected_constraints.is_some()
                    && expression_outcome::annotated_payload_carrier(
                        &annotation_type,
                        context.current_module,
                        context.adts,
                    )) {
                actual.selected_constraints
            } else {
                None
            };
            actual.ty = annotation_type;
            actual.accepted = accepted;
            actual.awaiting_private_return &= may_contribute;
            actual.selected_constraints = selected;
            (actual, may_contribute)
        }
        None => (
            context.infer_unannotated_initializer_outcome(expr, single_binding),
            true,
        ),
    }
}

// Recovery-only queries without declaration facts use this canonicalizer.
// Private signature discovery and admission queries must instead use
// PrivateSignatureInferContext::canonicalize_annotation_type.
pub(crate) fn canonicalize_private_annotation_type(
    ty: Type,
    uses: &[UseDecl],
    current_module: Option<&str>,
    current_package: Option<&str>,
    adts: &AdtRegistry,
    type_parameters: Option<&TypeParameterIdentityContext<'_>>,
) -> Type {
    crate::types::signature_collection::canonicalize_type_effects_with_context(
        ty,
        uses,
        &[],
        current_module,
        current_package,
        &[],
        adts,
        &BTreeMap::new(),
        type_parameters,
    )
}

pub(crate) fn private_function_body_bindings(
    function: &veln_ast::Function,
    signatures_by_path: &FunctionSignatureMap,
) -> PrivateBindings {
    let signature = function.name.as_ref().and_then(|name| {
        signatures_by_path.get(&(
            function.package_name.clone(),
            function.module_name.clone(),
            name.clone(),
        ))
    });
    let mut bindings = PrivateBindings::for_function(function);
    if function.callsite.is_some() {
        bindings.push(Binding::builtin_callsite());
    }
    bindings.extend(
        function
            .params
            .iter()
            .enumerate()
            .filter(|(_, param)| {
                valid_value_binding_name(&param.name)
                    && !(function.callsite.is_some() && param.name == "callsite")
            })
            .map(|(index, param)| {
                let ty = if param.is_variadic {
                    signature
                        .and_then(|signature| signature.variadic.clone())
                        .map(Type::list)
                        .unwrap_or_else(|| function_body_param_type(param))
                } else {
                    signature
                        .and_then(|signature| signature.params.get(index).cloned())
                        .unwrap_or_else(|| function_body_param_type(param))
                };
                Binding::new(param.name.clone(), ty)
            }),
    );
    bindings
}

#[cfg(test)]
mod recovery_joins_tests;

#[cfg(test)]
mod divisor_projection_tests;
