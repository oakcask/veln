use super::*;
use crate::types::TypeParameterIdentityContext;

pub(crate) fn infer_private_prelude_callback_return_types(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    adts: &AdtRegistry,
) {
    if omitted_private_return_functions(module).next().is_none() {
        return;
    }
    let uses = normal_use_decls(module);
    let initial_omitted_private_returns =
        omitted_private_returns_requiring_prelude_pass(module, functions, &uses, adts);
    if initial_omitted_private_returns.is_empty() {
        return;
    }
    let function_by_path = function_ast_map(module);
    let mut returns_by_path = functions
        .iter()
        .map(|function| {
            (
                (
                    function.package_name.clone(),
                    function.module_name.clone(),
                    function.name.clone(),
                ),
                function.return_type.clone(),
            )
        })
        .collect::<BTreeMap<_, _>>();

    let private_references = private_reference_map(
        module,
        &function_by_path,
        &modules_with_private_return_omissions(&initial_omitted_private_returns),
        &initial_omitted_private_returns,
    );
    let contributors = private_prelude_callback_constraint_contributors(
        module,
        &initial_omitted_private_returns,
        &returns_by_path,
        &function_by_path,
        &private_references,
        &uses,
        adts,
    );
    if contributors.is_empty() {
        return;
    }

    apply_private_prelude_callback_constraints(
        module,
        functions,
        adts,
        &uses,
        &function_by_path,
        &initial_omitted_private_returns,
        &contributors,
        &mut returns_by_path,
    );
}

#[allow(clippy::too_many_arguments)]
fn apply_private_prelude_callback_constraints(
    module: &SurfaceModule,
    functions: &mut [FunctionSignature],
    adts: &AdtRegistry,
    uses: &[UseDecl],
    function_by_path: &FunctionAstMap<'_>,
    omitted_private_returns: &BTreeSet<FunctionKey>,
    contributors: &BTreeSet<FunctionKey>,
    returns_by_path: &mut FunctionReturnMap,
) {
    // Select one monomorphic return constraint per callback. Later incompatible
    // uses are ordinary type mismatches rather than fixed-point updates.
    let mut selected_callback_returns = BTreeSet::new();
    let mut changed = true;
    while changed {
        changed = false;
        for function in module.functions.iter().filter(|function| {
            function_key(function).is_some_and(|key| contributors.contains(&key))
        }) {
            collect_private_prelude_callback_return_constraints(
                function,
                uses,
                function_by_path,
                omitted_private_returns,
                returns_by_path,
                &mut selected_callback_returns,
                adts,
                &mut changed,
            );
        }
        for function in functions.iter_mut() {
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                function.name.clone(),
            );
            if !omitted_private_returns.contains(&key) {
                continue;
            }
            if let Some(inferred) = returns_by_path.get(&key)
                && inferred != &function.return_type
                && !private_signature_contribution_has_foreign_type_parameter(
                    inferred,
                    &function.type_parameters,
                )
            {
                function.return_type = inferred.clone();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_private_prelude_callback_return_constraints(
    function: &Function,
    uses: &[UseDecl],
    function_by_path: &BTreeMap<FunctionKey, &Function>,
    omitted_private_returns: &BTreeSet<FunctionKey>,
    returns_by_path: &mut BTreeMap<FunctionKey, Type>,
    selected_callback_returns: &mut BTreeSet<FunctionKey>,
    adts: &AdtRegistry,
    changed: &mut bool,
) {
    #[cfg(test)]
    private_inference_counters::record_prelude_callback_scan();

    let type_parameters = TypeParameterIdentityContext::for_function(function);
    let mut bindings = function_parameter_bindings(function);
    if !function.type_binders.is_empty() {
        for binding in bindings.iter_mut() {
            binding.ty = canonicalize_private_annotation_type(
                binding.ty.clone(),
                uses,
                function.module_name.as_deref(),
                function.package_name.as_deref(),
                adts,
                Some(&type_parameters),
            );
        }
    }
    let declared_return = function.return_type.as_deref().map(|return_type| {
        let ty = parse_type_or_unknown(Some(return_type));
        if function.type_binders.is_empty() {
            ty
        } else {
            canonicalize_private_annotation_type(
                ty,
                uses,
                function.module_name.as_deref(),
                function.package_name.as_deref(),
                adts,
                Some(&type_parameters),
            )
        }
    });
    collect_private_prelude_callback_body_constraints(
        &function.body,
        declared_return.as_ref(),
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        uses,
        &type_parameters,
        function_by_path,
        omitted_private_returns,
        returns_by_path,
        selected_callback_returns,
        adts,
        changed,
        &mut bindings,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_private_prelude_callback_body_constraints(
    body: &[BodyLine],
    tail_expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    uses: &[UseDecl],
    type_parameters: &TypeParameterIdentityContext<'_>,
    function_by_path: &BTreeMap<FunctionKey, &Function>,
    omitted_private_returns: &BTreeSet<FunctionKey>,
    returns_by_path: &mut BTreeMap<FunctionKey, Type>,
    selected_callback_returns: &mut BTreeSet<FunctionKey>,
    adts: &AdtRegistry,
    changed: &mut bool,
    bindings: &mut PrivateBindings,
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
                        ty
                    } else {
                        canonicalize_private_annotation_type(
                            ty,
                            uses,
                            current_module,
                            current_package,
                            adts,
                            Some(type_parameters),
                        )
                    }
                });
                collect_private_prelude_callback_expr_constraints(
                    expr,
                    annotation_type.as_ref(),
                    &mut PrivatePreludeCallbackConstraintContext {
                        current_module,
                        current_package,
                        uses,
                        type_parameters,
                        bindings,
                        function_by_path,
                        omitted_private_returns,
                        returns_by_path,
                        selected_callback_returns,
                        adts,
                        changed,
                    },
                );
                collect_private_callback_let_bindings(
                    pattern,
                    expr,
                    annotation_type,
                    &PrivateCallbackBindingContext {
                        current_module,
                        current_package,
                        uses,
                        function_by_path,
                        returns_by_path,
                        adts,
                    },
                    bindings,
                );
            }
            BodyLineKind::Expr { expr } => {
                let expected = (index + 1 == body.len()).then_some(tail_expected).flatten();
                collect_private_prelude_callback_expr_constraints(
                    expr,
                    expected,
                    &mut PrivatePreludeCallbackConstraintContext {
                        current_module,
                        current_package,
                        uses,
                        type_parameters,
                        bindings,
                        function_by_path,
                        omitted_private_returns,
                        returns_by_path,
                        selected_callback_returns,
                        adts,
                        changed,
                    },
                );
            }
            BodyLineKind::Defer { body, .. } => {
                let binding_count = bindings.len();
                record_scoped_binding_count(bindings);
                collect_private_prelude_callback_body_constraints(
                    body,
                    Some(&Type::unit()),
                    current_module,
                    current_package,
                    uses,
                    type_parameters,
                    function_by_path,
                    omitted_private_returns,
                    returns_by_path,
                    selected_callback_returns,
                    adts,
                    changed,
                    bindings,
                );
                bindings.truncate(binding_count);
            }
        }
    }
}

pub(crate) fn private_prelude_callback_constraint_contributors(
    module: &SurfaceModule,
    omitted_private_returns: &BTreeSet<FunctionKey>,
    returns_by_path: &FunctionReturnMap,
    function_by_path: &FunctionAstMap<'_>,
    private_references: &PrivateReferenceMap,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> BTreeSet<FunctionKey> {
    let modules_with_omitted_returns = omitted_private_returns
        .iter()
        .map(|key| (key.0.clone(), key.1.clone()))
        .collect::<BTreeSet<_>>();
    module
        .functions
        .iter()
        .filter(|function| {
            modules_with_omitted_returns
                .contains(&(function.package_name.clone(), function.module_name.clone()))
        })
        .filter_map(|function| {
            let key = function_key(function)?;
            if !omitted_private_returns.contains(&key)
                && !private_references.get(&key).is_some_and(|references| {
                    references
                        .iter()
                        .any(|reference| omitted_private_returns.contains(reference))
                })
            {
                return None;
            }
            private_prelude_callback_function_can_constrain(
                function,
                &key,
                omitted_private_returns,
                returns_by_path,
                function_by_path,
                uses,
                adts,
            )
            .then_some(key)
        })
        .collect()
}

pub(crate) fn private_prelude_callback_function_can_constrain(
    function: &Function,
    key: &FunctionKey,
    omitted_private_returns: &BTreeSet<FunctionKey>,
    returns_by_path: &FunctionReturnMap,
    function_by_path: &FunctionAstMap<'_>,
    uses: &[UseDecl],
    adts: &AdtRegistry,
) -> bool {
    if omitted_private_returns.contains(key)
        && returns_by_path.get(key).is_some_and(|return_type| {
            private_tail_can_use_expected(function, return_type, uses, adts)
        })
    {
        return true;
    }

    #[cfg(test)]
    private_inference_counters::record_prelude_callback_discovery_scan();

    let mut bindings = function_parameter_bindings(function);
    let declared_return = function
        .return_type
        .as_deref()
        .map(|return_type| parse_type_or_unknown(Some(return_type)));
    let context = PrivatePreludeCallbackDiscoveryContext {
        current_module: function.module_name.as_deref(),
        current_package: function.package_name.as_deref(),
        uses,
        omitted_private_returns,
        returns_by_path,
        function_by_path,
        adts,
    };
    private_prelude_callback_body_references_slot(
        &function.body,
        declared_return.as_ref(),
        &context,
        &mut bindings,
    )
}

struct PrivatePreludeCallbackDiscoveryContext<'a, 'function> {
    current_module: Option<&'a str>,
    current_package: Option<&'a str>,
    uses: &'a [UseDecl],
    omitted_private_returns: &'a BTreeSet<FunctionKey>,
    returns_by_path: &'a FunctionReturnMap,
    function_by_path: &'a FunctionAstMap<'function>,
    adts: &'a AdtRegistry,
}

fn private_prelude_callback_body_references_slot(
    body: &[BodyLine],
    tail_expected: Option<&Type>,
    context: &PrivatePreludeCallbackDiscoveryContext<'_, '_>,
    bindings: &mut PrivateBindings,
) -> bool {
    for (index, line) in body.iter().enumerate() {
        match &line.kind {
            BodyLineKind::Let {
                pattern,
                annotation,
                expr,
                ..
            } => {
                let annotation_type = annotation
                    .as_deref()
                    .map(|annotation| parse_type_or_unknown(Some(annotation)));
                let mut reference_context = PrivatePreludeCallbackReferenceContext {
                    current_module: context.current_module,
                    current_package: context.current_package,
                    uses: context.uses,
                    bindings,
                    omitted_private_returns: context.omitted_private_returns,
                    returns_by_path: context.returns_by_path,
                    function_by_path: context.function_by_path,
                    adts: context.adts,
                };
                if private_prelude_callback_expr_references_slot(
                    expr,
                    annotation_type.as_ref(),
                    &mut reference_context,
                ) {
                    return true;
                }
                collect_private_callback_let_bindings(
                    pattern,
                    expr,
                    annotation_type,
                    &PrivateCallbackBindingContext {
                        current_module: context.current_module,
                        current_package: context.current_package,
                        uses: context.uses,
                        function_by_path: context.function_by_path,
                        returns_by_path: context.returns_by_path,
                        adts: context.adts,
                    },
                    bindings,
                );
            }
            BodyLineKind::Expr { expr } => {
                let expected = (index + 1 == body.len()).then_some(tail_expected).flatten();
                let mut reference_context = PrivatePreludeCallbackReferenceContext {
                    current_module: context.current_module,
                    current_package: context.current_package,
                    uses: context.uses,
                    bindings,
                    omitted_private_returns: context.omitted_private_returns,
                    returns_by_path: context.returns_by_path,
                    function_by_path: context.function_by_path,
                    adts: context.adts,
                };
                if private_prelude_callback_expr_references_slot(
                    expr,
                    expected,
                    &mut reference_context,
                ) {
                    return true;
                }
            }
            BodyLineKind::Defer { body, .. } => {
                let binding_count = bindings.len();
                record_scoped_binding_count(bindings);
                let references_slot = private_prelude_callback_body_references_slot(
                    body,
                    Some(&Type::unit()),
                    context,
                    bindings,
                );
                bindings.truncate(binding_count);
                if references_slot {
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) fn private_prelude_callback_expr_references_slot(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivatePreludeCallbackReferenceContext<'_>,
) -> bool {
    if let ExprKind::NamePath { segments, .. } = &expr.kind
        && expected.is_some_and(|expected| {
            private_callback_return_constraint_can_update(segments, expected, context)
        })
    {
        return true;
    }
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            let direct_reference =
                private_prelude_callback_call_references_slot(callee, args, expected, context);
            direct_reference
                || !matches!(callee.kind, ExprKind::NamePath { .. })
                    && private_prelude_callback_expr_references_slot(callee, None, context)
                || args
                    .iter()
                    .any(|arg| private_prelude_callback_expr_references_slot(arg, None, context))
        }
        ExprKind::List(_) | ExprKind::Dict(_) | ExprKind::Record(_) => {
            private_prelude_callback_collection_references_slot(expr, expected, context)
        }
        ExprKind::Perform { .. }
        | ExprKind::Handle { .. }
        | ExprKind::SchemaDecode { .. }
        | ExprKind::SchemaValidate { .. }
        | ExprKind::SchemaEncode { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::Try { .. }
        | ExprKind::Prefix { .. } => {
            private_prelude_callback_wrapped_expr_references_slot(expr, expected, context)
        }
        ExprKind::Match { .. } | ExprKind::If { .. } | ExprKind::Binary { .. } => {
            private_prelude_callback_control_flow_references_slot(expr, expected, context)
        }
        ExprKind::Begin { body, .. } => {
            let binding_count = context.bindings.len();
            record_scoped_binding_count(context.bindings);
            let discovery_context = PrivatePreludeCallbackDiscoveryContext {
                current_module: context.current_module,
                current_package: context.current_package,
                uses: context.uses,
                omitted_private_returns: context.omitted_private_returns,
                returns_by_path: context.returns_by_path,
                function_by_path: context.function_by_path,
                adts: context.adts,
            };
            let references_slot = private_prelude_callback_body_references_slot(
                body,
                expected,
                &discovery_context,
                context.bindings,
            );
            context.bindings.truncate(binding_count);
            references_slot
        }
        ExprKind::NamePath { .. }
        | ExprKind::Missing
        | ExprKind::Hole { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral { .. }
        | ExprKind::BoolLiteral(_)
        | ExprKind::Unit
        | ExprKind::TypeApply { .. } => false,
    }
}

pub(crate) fn private_prelude_callback_wrapped_expr_references_slot(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivatePreludeCallbackReferenceContext<'_>,
) -> bool {
    match &expr.kind {
        ExprKind::Perform { args, .. } => args
            .iter()
            .any(|arg| private_prelude_callback_expr_references_slot(arg, None, context)),
        ExprKind::Handle { body, entries } => {
            private_prelude_callback_expr_references_slot(body, expected, context)
                || entries
                    .iter()
                    .flat_map(|entry| &entry.args)
                    .any(|arg| private_prelude_callback_expr_references_slot(arg, None, context))
        }
        ExprKind::SchemaDecode { input, base, .. } => {
            private_prelude_callback_expr_references_slot(
                input,
                Some(&Type::named("ByteView", Vec::new())),
                context,
            ) || private_prelude_callback_expr_references_slot(
                base,
                Some(&Type::named("ByteOffset", Vec::new())),
                context,
            )
        }
        ExprKind::SchemaEncode { value, .. }
        | ExprKind::FieldAccess { base: value, .. }
        | ExprKind::Try { expr: value, .. }
        | ExprKind::Prefix { expr: value, .. } => {
            private_prelude_callback_expr_references_slot(value, None, context)
        }
        ExprKind::SchemaValidate { value, base, .. } => {
            private_prelude_callback_expr_references_slot(value, None, context)
                || private_prelude_callback_expr_references_slot(
                    base,
                    Some(&Type::named("ByteOffset", Vec::new())),
                    context,
                )
        }
        _ => false,
    }
}

pub(crate) fn private_prelude_callback_control_flow_references_slot(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivatePreludeCallbackReferenceContext<'_>,
) -> bool {
    match &expr.kind {
        ExprKind::Match { scrutinee, arms } => {
            private_prelude_callback_expr_references_slot(scrutinee, None, context)
                || arms.iter().any(|arm| {
                    private_prelude_callback_expr_references_slot(&arm.expr, expected, context)
                })
        }
        ExprKind::If {
            condition,
            then_branch,
            else_if_branches,
            else_branch,
        } => {
            let unit = Type::unit();
            let expected = if else_branch.is_none() {
                Some(&unit)
            } else {
                expected
            };
            private_prelude_callback_expr_references_slot(condition, Some(&Type::bool()), context)
                || private_prelude_callback_expr_references_slot(then_branch, expected, context)
                || else_if_branches.iter().any(|branch| {
                    private_prelude_callback_expr_references_slot(
                        &branch.condition,
                        Some(&Type::bool()),
                        context,
                    ) || private_prelude_callback_expr_references_slot(
                        &branch.expr,
                        expected,
                        context,
                    )
                })
                || else_branch.as_ref().is_some_and(|else_branch| {
                    private_prelude_callback_expr_references_slot(else_branch, expected, context)
                })
        }
        ExprKind::Binary { left, right, .. } => {
            private_prelude_callback_expr_references_slot(left, expected, context)
                || private_prelude_callback_expr_references_slot(right, expected, context)
        }
        _ => false,
    }
}

pub(crate) fn private_prelude_callback_call_references_slot(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivatePreludeCallbackReferenceContext<'_>,
) -> bool {
    let mut failures = 0;
    let Some(params) = private_prelude_callback_call_params(
        callee,
        args,
        expected,
        &mut PrivateSignatureInferContext {
            current_module: context.current_module,
            current_package: context.current_package,
            uses: context.uses,
            type_parameters: None,
            bindings: context.bindings,
            signatures_by_path: None,
            returns_by_path: context.returns_by_path,
            adts: context.adts,
            failures: &mut failures,
            expected_is_admitted: false,
        },
        context.function_by_path,
    ) else {
        return false;
    };
    args.iter()
        .zip(params.iter())
        .any(|(arg, param)| private_prelude_callback_arg_references_slot(arg, param, context))
}

pub(crate) struct PrivatePreludeCallbackReferenceContext<'a> {
    pub(crate) current_module: Option<&'a str>,
    pub(crate) current_package: Option<&'a str>,
    pub(crate) uses: &'a [UseDecl],
    pub(crate) bindings: &'a mut PrivateBindings,
    pub(crate) omitted_private_returns: &'a BTreeSet<FunctionKey>,
    pub(crate) returns_by_path: &'a FunctionReturnMap,
    pub(crate) function_by_path: &'a FunctionAstMap<'a>,
    pub(crate) adts: &'a AdtRegistry,
}

pub(crate) fn private_prelude_callback_arg_references_slot(
    expr: &Expr,
    expected: &Type,
    context: &mut PrivatePreludeCallbackReferenceContext<'_>,
) -> bool {
    match &expr.kind {
        ExprKind::NamePath { segments, .. } => {
            private_callback_return_constraint_can_update(segments, expected, context)
        }
        _ => private_prelude_callback_expr_references_slot(expr, Some(expected), context),
    }
}
