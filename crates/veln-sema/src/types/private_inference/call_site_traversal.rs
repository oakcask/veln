use super::*;
use crate::types::TypeParameterIdentityContext;

pub(crate) struct PrivateCallSiteConstraintContext<'a> {
    pub(crate) uses: &'a [UseDecl],
    pub(crate) function_by_path: &'a FunctionAstMap<'a>,
    pub(crate) omitted_private_slots: &'a PrivateSlotMap,
    pub(crate) signatures_by_path: &'a FunctionSignatureMap,
    pub(crate) returns_by_path: &'a FunctionReturnMap,
    pub(crate) functions: &'a mut [FunctionSignature],
    pub(crate) adts: &'a AdtRegistry,
    pub(crate) changed: &'a mut bool,
}

pub(crate) struct PrivateCallSiteExprContext<'a, 'b> {
    pub(crate) current_module: Option<&'b str>,
    pub(crate) current_package: Option<&'b str>,
    pub(crate) caller_key: Option<&'b FunctionKey>,
    pub(crate) type_parameters: &'b TypeParameterIdentityContext<'b>,
    pub(crate) bindings: &'b mut PrivateBindings,
    pub(crate) constraints: &'b mut PrivateCallSiteConstraintContext<'a>,
}

pub(crate) struct PrivateCallbackBindingContext<'a, 'function> {
    pub(crate) current_module: Option<&'a str>,
    pub(crate) current_package: Option<&'a str>,
    pub(crate) uses: &'a [UseDecl],
    pub(crate) signatures_by_path: Option<&'a FunctionSignatureMap>,
    pub(crate) function_by_path: &'a FunctionAstMap<'function>,
    pub(crate) returns_by_path: &'a FunctionReturnMap,
    pub(crate) adts: &'a AdtRegistry,
}

pub(crate) fn collect_private_call_site_constraints(
    function: &Function,
    context: &mut PrivateCallSiteConstraintContext<'_>,
) {
    #[cfg(test)]
    private_inference_counters::record_call_site_scan();

    let current_module = function.module_name.as_deref();
    let current_package = function.package_name.as_deref();
    let caller_key = function.name.as_ref().map(|name| {
        (
            function.package_name.clone(),
            function.module_name.clone(),
            name.clone(),
        )
    });
    let type_parameters = TypeParameterIdentityContext::for_function(function);
    let mut bindings = private_function_body_bindings(function, context.signatures_by_path);
    let declared_return = private_call_site_declared_return(
        function,
        caller_key.as_ref(),
        context.signatures_by_path,
        context.uses,
    );

    collect_private_call_site_body_constraints(
        &function.body,
        declared_return.as_ref(),
        current_module,
        current_package,
        caller_key.as_ref(),
        &type_parameters,
        &mut bindings,
        context,
    );
}

fn private_call_site_declared_return(
    function: &Function,
    caller_key: Option<&FunctionKey>,
    signatures_by_path: &FunctionSignatureMap,
    uses: &[UseDecl],
) -> Option<Type> {
    if function.type_binders.is_empty()
        && let Some(return_type) = function.return_type.as_deref()
    {
        return Some(signatures_by_path.canonicalize_annotation_effect_labels(
            &parse_type_or_unknown(Some(return_type)),
            uses,
            function.module_name.as_deref(),
            function.package_name.as_deref(),
        ));
    }
    caller_key
        .and_then(|key| signatures_by_path.get(key))
        .map(|signature| signature.return_type.clone())
        .filter(|ty| !ty.contains_unknown())
}

#[allow(clippy::too_many_arguments)]
fn collect_private_call_site_body_constraints(
    body: &[BodyLine],
    tail_expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    caller_key: Option<&FunctionKey>,
    type_parameters: &TypeParameterIdentityContext<'_>,
    bindings: &mut PrivateBindings,
    context: &mut PrivateCallSiteConstraintContext<'_>,
) {
    for (index, line) in body.iter().enumerate() {
        match &line.kind {
            BodyLineKind::Let {
                pattern,
                annotation,
                expr,
                ..
            } => {
                let annotation_type = annotation.as_deref().map(|annotation| {
                    let ty = parse_type_or_unknown(Some(annotation));
                    if type_parameters.name_count() == 0 {
                        context
                            .signatures_by_path
                            .canonicalize_annotation_effect_labels(
                                &ty,
                                context.uses,
                                current_module,
                                current_package,
                            )
                    } else {
                        context.signatures_by_path.canonicalize_annotation_type(
                            ty,
                            context.uses,
                            current_module,
                            current_package,
                            context.adts,
                            Some(type_parameters),
                        )
                    }
                });
                collect_private_call_site_expr_constraints(
                    expr,
                    annotation_type.as_ref(),
                    &mut PrivateCallSiteExprContext {
                        current_module,
                        current_package,
                        caller_key,
                        type_parameters,
                        bindings,
                        constraints: context,
                    },
                );
                collect_private_callback_let_bindings(
                    pattern,
                    expr,
                    annotation_type,
                    &PrivateCallbackBindingContext {
                        current_module,
                        current_package,
                        uses: context.uses,
                        signatures_by_path: Some(context.signatures_by_path),
                        function_by_path: context.function_by_path,
                        returns_by_path: context.returns_by_path,
                        adts: context.adts,
                    },
                    bindings,
                );
            }
            BodyLineKind::Expr { expr } => {
                let expected = (index + 1 == body.len()).then_some(tail_expected).flatten();
                collect_private_call_site_expr_constraints(
                    expr,
                    expected,
                    &mut PrivateCallSiteExprContext {
                        current_module,
                        current_package,
                        caller_key,
                        type_parameters,
                        bindings,
                        constraints: context,
                    },
                );
            }
            BodyLineKind::Defer { body, .. } => {
                let binding_count = bindings.len();
                record_scoped_binding_count(bindings);
                collect_private_call_site_body_constraints(
                    body,
                    Some(&Type::unit()),
                    current_module,
                    current_package,
                    caller_key,
                    type_parameters,
                    bindings,
                    context,
                );
                bindings.truncate(binding_count);
            }
        }
    }
}

pub(crate) fn collect_private_callback_let_bindings(
    pattern: &Pattern,
    expression: &Expr,
    annotation_type: Option<Type>,
    context: &PrivateCallbackBindingContext<'_, '_>,
    bindings: &mut PrivateBindings,
) {
    let can_preserve_alias =
        annotation_type.is_none() && matches!(pattern.kind, PatternKind::Binding(_));
    let initializer_private_function = can_preserve_alias
        .then(|| {
            private_expr_reference_target(
                expression,
                context.current_module,
                context.current_package,
                context.function_by_path,
                bindings,
            )
        })
        .flatten();
    let scheme = can_preserve_alias
        .then(|| {
            private_transparent_generic_scheme(
                expression,
                bindings,
                context.current_module,
                context.current_package,
                context.uses,
                context.signatures_by_path,
            )
        })
        .flatten();
    let mut recovery_only = crate::semantic_model::ResultRecovery::default();
    let mut selected_constraints = None;
    let mut selection_prefix_refusal = crate::semantic_model::ResultRecovery::default();
    let ty = if let Some(ty) = annotation_type {
        if let Some(outcome) =
            probe_annotated_callback_initializer(expression, &ty, context, bindings)
        {
            selection_prefix_refusal = outcome.selection_prefix_for_binding();
            selected_constraints = outcome.selected_constraints;
            recovery_only = outcome.recovery_only;
        }
        ty
    } else if let Some(scheme) = &scheme {
        scheme.ty()
    } else {
        let outcome = infer_callback_initializer(expression, None, context, bindings);
        selection_prefix_refusal = outcome.selection_prefix_for_binding();
        selected_constraints = outcome.selected_constraints;
        recovery_only = outcome.recovery_only;
        outcome.ty
    };
    let count = bindings.len();
    collect_let_pattern_bindings(pattern, &ty, initializer_private_function, bindings);
    let new_bindings = &mut bindings[count..];
    apply_result_recovery_to_pattern(pattern, Some(&ty), &recovery_only, new_bindings);
    apply_selected_constraints_to_pattern(
        pattern,
        Some(&ty),
        selected_constraints.as_ref(),
        new_bindings,
    );
    apply_selection_prefix_refusal_to_pattern(
        pattern,
        Some(&ty),
        &selection_prefix_refusal,
        new_bindings,
    );
    if let Some(binding) = bindings.get_mut(count) {
        binding.generic_scheme = scheme;
    }
}

fn probe_annotated_callback_initializer(
    expression: &Expr,
    ty: &Type,
    context: &PrivateCallbackBindingContext<'_, '_>,
    bindings: &mut PrivateBindings,
) -> Option<PrivateExprInference> {
    if !initializer_may_carry_recovery(expression, bindings, context)
        && !expression_outcome::annotated_payload_carrier(ty, context.current_module, context.adts)
    {
        return None;
    }
    // Read result provenance without committing any contextual completions.
    bindings.begin_inference_transaction();
    let outcome = infer_callback_initializer(expression, Some(ty), context, bindings);
    bindings.rollback_inference_transaction();
    Some(outcome)
}

fn infer_callback_initializer(
    expression: &Expr,
    expected: Option<&Type>,
    context: &PrivateCallbackBindingContext<'_, '_>,
    bindings: &mut PrivateBindings,
) -> PrivateExprInference {
    infer_private_signature_expr_type_with_failures(
        expression,
        expected,
        context.current_module,
        context.current_package,
        context.uses,
        bindings,
        context.signatures_by_path,
        context.returns_by_path,
        context.adts,
        &mut 0,
    )
}

// An annotation determines a type, but does not prove that computing the
// initializer produced an admitted value. Avoid a second inference traversal
// of annotated initializers that have no possible zero-divisor provenance.
fn initializer_may_carry_recovery(
    expr: &Expr,
    bindings: &PrivateBindings,
    context: &PrivateCallbackBindingContext<'_, '_>,
) -> bool {
    let mut pending = vec![expr];
    let mut constants = crate::operator_rules::ConstantIntegers::default();
    while let Some(expr) = pending.pop() {
        match &expr.kind {
            ExprKind::Binary { op, right, .. } if constants.is_zero_divisor(*op, right) => {
                return true;
            }
            ExprKind::NamePath { segments, .. } => {
                if let [name] = segments.as_slice()
                    && let Some(index) = bindings.visible_index(name)
                {
                    let local = &bindings[index];
                    if local.argument_refusal() != ValueRefusal::None {
                        return true;
                    }
                } else if context
                    .signatures_by_path
                    .and_then(|signatures| {
                        private_call_site_declared_signature(
                            segments,
                            context.current_module,
                            context.current_package,
                            context.uses,
                            signatures,
                        )
                    })
                    .is_some_and(|signature| signature.refused_divisor_return)
                {
                    return true;
                }
            }
            _ => expr.for_each_child(&mut |child| pending.push(child)),
        }
    }
    false
}

pub(crate) fn collect_private_call_site_expr_constraints(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            collect_private_call_site_call_constraints(callee, args, expected, context);
        }
        ExprKind::List(_)
        | ExprKind::Dict(_)
        | ExprKind::Record(_)
        | ExprKind::Perform { .. }
        | ExprKind::Handle { .. }
        | ExprKind::SchemaDecode { .. }
        | ExprKind::SchemaValidate { .. }
        | ExprKind::SchemaEncode { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::Try { .. }
        | ExprKind::Prefix { .. }
        | ExprKind::If { .. }
        | ExprKind::Binary { .. } => {
            any_private_constraint_child(expr, expected, &mut |child, child_expected| {
                collect_private_call_site_expr_constraints(child, child_expected, context);
                false
            });
        }
        ExprKind::Match { scrutinee, arms } => {
            let scrutinee_expected = match infer_match_scrutinee_type_from_constructor_patterns(
                arms,
                context.current_module,
                context.constraints.uses,
                context.constraints.adts,
            ) {
                MatchScrutineePatternInference::Inferred(ty) => Some(ty),
                MatchScrutineePatternInference::Uninferred
                | MatchScrutineePatternInference::Ambiguous(_) => None,
            };
            collect_private_call_site_expr_constraints(
                scrutinee,
                scrutinee_expected.as_ref(),
                context,
            );
            for arm in arms {
                collect_private_call_site_expr_constraints(&arm.expr, expected, context);
            }
        }
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
            let binding_count = context.bindings.len();
            record_scoped_binding_count(context.bindings);
            collect_private_call_site_body_constraints(
                body,
                expected,
                context.current_module,
                context.current_package,
                context.caller_key,
                context.type_parameters,
                context.bindings,
                context.constraints,
            );
            context.bindings.truncate(binding_count);
        }
        ExprKind::NamePath { segments, .. } => {
            collect_private_parameter_constraints(segments, expected, context);
            collect_private_function_value_constraints(segments, expected, context);
        }
        ExprKind::Missing
        | ExprKind::Hole { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral { .. }
        | ExprKind::BoolLiteral(_)
        | ExprKind::Unit
        | ExprKind::TypeApply { .. } => {}
    }
}

pub(crate) fn collect_private_parameter_constraints(
    segments: &[String],
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let Some(expected) = expected.filter(|ty| !ty.contains_unknown()) else {
        return;
    };
    let [name] = segments else {
        return;
    };
    let Some(caller_key) = context.caller_key else {
        return;
    };
    let Some((omitted_params, _)) = context.constraints.omitted_private_slots.get(caller_key)
    else {
        return;
    };
    let Some(function) = context.constraints.function_by_path.get(caller_key) else {
        return;
    };
    let Some(index) = function
        .params
        .iter()
        .position(|param| param.name == *name && parameter_annotation_is_omitted(param))
    else {
        return;
    };
    if !omitted_params.get(index).copied().unwrap_or(false) {
        return;
    }
    if function.params[index].is_variadic {
        let Some(item_type) = expected.vec_part().filter(|ty| !ty.contains_unknown()) else {
            return;
        };
        update_private_signature_variadic(
            context.constraints.functions,
            caller_key,
            item_type.clone(),
            context.constraints.changed,
        );
    } else {
        update_private_signature_param(
            context.constraints.functions,
            caller_key,
            index,
            expected.clone(),
            context.constraints.changed,
        );
    }
}

pub(crate) fn collect_private_call_site_call_constraints(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let Some(target_key) = private_same_module_call_target(
        callee,
        context.current_module,
        context.current_package,
        context.constraints.function_by_path,
    ) else {
        collect_private_call_site_non_target_call_args(callee, args, expected, context);
        return;
    };

    let is_recursive_edge = context.caller_key == Some(&target_key);
    if !is_recursive_edge
        && let Some((omitted_params, omitted_return)) =
            context.constraints.omitted_private_slots.get(&target_key)
    {
        collect_private_omitted_call_constraints(
            &target_key,
            args,
            expected,
            omitted_params,
            *omitted_return,
            context,
        );
    }

    if context
        .constraints
        .omitted_private_slots
        .contains_key(&target_key)
    {
        return;
    }
    let Some(target_params) = context
        .constraints
        .signatures_by_path
        .get(&target_key)
        .map(|signature| signature.params.to_vec())
    else {
        return;
    };
    for (index, arg) in args.iter().enumerate() {
        let arg_expected = target_params
            .get(index)
            .filter(|ty| private_expected_can_constrain(ty));
        collect_private_call_site_expr_constraints(arg, arg_expected, context);
    }
}

fn collect_private_omitted_call_constraints(
    target_key: &FunctionKey,
    args: &[Expr],
    expected: Option<&Type>,
    omitted_params: &[bool],
    omitted_return: bool,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    if let Some(target_params) = context
        .constraints
        .signatures_by_path
        .get(target_key)
        .map(|signature| signature.params.to_vec())
    {
        for (index, arg) in args.iter().enumerate() {
            if omitted_params.get(index).copied().unwrap_or(false) {
                let mut failures = 0;
                let actual = infer_private_signature_expr_type_with_failures(
                    arg,
                    None,
                    context.current_module,
                    context.current_package,
                    context.constraints.uses,
                    context.bindings,
                    Some(context.constraints.signatures_by_path),
                    context.constraints.returns_by_path,
                    context.constraints.adts,
                    &mut failures,
                );
                // Recovery shapes support independent diagnostics, not an
                // omitted signature slot. In particular, an unresolved unused
                // explicit binder can leave a concrete but rejected result.
                // Whole-expression refusal still rejects invocation evidence.
                // Only an independently eligible selected value may constrain
                // this omitted slot despite a rejected sibling computation.
                if !actual.signature_constraint_recovery().has_recovery()
                    && !actual.ty.contains_unknown()
                {
                    update_private_signature_param(
                        context.constraints.functions,
                        target_key,
                        index,
                        actual.ty,
                        context.constraints.changed,
                    );
                }
            }
            let arg_expected = target_params
                .get(index)
                .filter(|ty| private_expected_can_constrain(ty));
            collect_private_call_site_expr_constraints(arg, arg_expected, context);
        }
    }

    if omitted_return
        && let Some(expected) = expected
        && !expected.contains_unknown()
    {
        update_private_signature_return(
            context.constraints.functions,
            target_key,
            expected.clone(),
            context.constraints.changed,
        );
    }
}

pub(crate) fn collect_private_call_site_non_target_call_args(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateCallSiteExprContext<'_, '_>,
) {
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        for arg in args {
            collect_private_call_site_expr_constraints(arg, None, context);
        }
        return;
    };
    let params = private_call_site_non_target_params(segments, args, expected, context);
    for (index, arg) in args.iter().enumerate() {
        let arg_expected = params
            .get(index)
            .filter(|ty| private_expected_can_constrain(ty));
        collect_private_call_site_expr_constraints(arg, arg_expected, context);
    }
}
