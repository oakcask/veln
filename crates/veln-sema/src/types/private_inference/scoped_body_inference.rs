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

pub(crate) fn infer_private_function_tail_type(
    function: &veln_ast::Function,
    uses: &[UseDecl],
    signatures_by_path: &FunctionSignatureMap,
    returns_by_path: &BTreeMap<FunctionKey, Type>,
    adts: &AdtRegistry,
) -> Type {
    #[cfg(test)]
    private_inference_counters::record_body_return_scan();

    let mut bindings = private_function_body_bindings(function, signatures_by_path);
    let mut failures = 0;
    let type_parameters = TypeParameterIdentityContext::for_function(function);
    infer_private_body_type(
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
    )
    .ty
}

#[allow(clippy::too_many_arguments)]
pub(super) fn infer_private_body_type(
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
) -> PrivateExprInference {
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
        effect_declarations: None,
        accepted: true,
    };
    infer_private_body_lines(body, expected, &mut context)
}

pub(super) fn infer_private_body_lines(
    body: &[BodyLine],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let mut tail = PrivateExprInference::successful(Type::unit());
    let mut body_may_contribute = true;
    for (index, line) in body.iter().enumerate() {
        let line_expected = (index + 1 == body.len()).then_some(expected).flatten();
        let (line_tail, line_may_contribute) = if context.expected_is_admitted
            && let Some(expected) = line_expected
            && let BodyLineKind::Expr { expr } = &line.kind
        {
            // Resolve completion context only after preceding branch locals
            // have their own inferred types, not against the enclosing scope.
            let projected = crate::aggregate_type_join::expression_admitted_context(
                expr,
                expected,
                context.adts,
                context.current_module,
                context.uses,
                &|name| context.projection_local_context(name),
            );
            (context.infer_admitted_outcome(expr, &projected), true)
        } else if index + 1 == body.len()
            && let BodyLineKind::Expr { expr } = &line.kind
        {
            // A block tail belongs to the enclosing argument query. Honor its
            // shape-probe retry budget; reopening it here multiplies nested
            // subtree checks. Initializers use the same budget;
            // complete queries still infer and complete block-local monotypes.
            (context.infer_outcome(expr, line_expected), true)
        } else {
            infer_private_body_line(line, line_expected, context)
        };
        tail = line_tail;
        body_may_contribute &= line_may_contribute;
    }
    tail.may_contribute &= body_may_contribute;
    tail.accepted &= context.accepted;
    tail
}

fn infer_private_body_line(
    line: &BodyLine,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (PrivateExprInference, bool) {
    match &line.kind {
        BodyLineKind::Let {
            pattern,
            annotation,
            expr,
            ..
        } => infer_private_let_line(pattern, annotation.as_deref(), expr, context),
        BodyLineKind::Expr { expr } => (infer_private_body_expr(expr, expected, context), true),
        BodyLineKind::Defer { body, .. } => {
            let expected_is_admitted = context.expected_is_admitted;
            context.expected_is_admitted = false;
            context.infer_body(body, Some(&Type::unit()));
            context.expected_is_admitted = expected_is_admitted;
            (PrivateExprInference::successful(Type::unit()), true)
        }
    }
}

fn infer_private_let_line(
    pattern: &Pattern,
    annotation: Option<&str>,
    expr: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> (PrivateExprInference, bool) {
    let alias_source = matches!(pattern.kind, PatternKind::Binding(_))
        .then(|| context.bindings.transparent_local_index(expr))
        .flatten();
    let annotation_type = annotation.map(|annotation| {
        canonicalize_private_annotation_type(
            parse_type_or_unknown(Some(annotation)),
            context.uses,
            context.current_module,
            context.current_package,
            context.adts,
            context.type_parameters,
        )
    });
    let (ty, may_contribute) = match annotation_type {
        Some(annotation_type) => {
            let actual = infer_private_body_expr(expr, Some(&annotation_type), context);
            let may_contribute = crate::type_relations::is_assignable_nested_with_registry(
                &annotation_type,
                &actual.ty,
                context.adts,
            );
            if !may_contribute {
                *context.failures += 1;
            }
            (annotation_type, may_contribute)
        }
        None => (infer_private_body_expr(expr, None, context).ty, true),
    };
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
    let count = context.bindings.len();
    collect_pattern_bindings(pattern, &ty, context.bindings);
    if context.bindings.len() > count {
        context.bindings.link_monotype_alias(count, alias_source);
    }
    if let Some(binding) = context.bindings.get_mut(count) {
        binding.generic_scheme = scheme;
    }
    (
        PrivateExprInference::successful(Type::unit()),
        may_contribute,
    )
}

fn infer_private_body_expr(
    expr: &Expr,
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    // A no-retry argument query includes its initializers, not just its tail.
    // Keep their shape and acceptance separate until the enclosing query has
    // enough context to retry. Full body roots still allow local completion.
    let retry = context.retry_generic_arguments;
    if !retry && incomplete_effect_call_bindings(&[expr], context.bindings).is_some() {
        // An initializer using an earlier incomplete local is an independent
        // completion root (first(xs, [42]); xs). Without this, its tail cannot
        // supply even shape evidence to the enclosing call. Do not reopen the
        // budget for context-independent nested expressions.
        context.retry_generic_arguments = true;
    }
    let outcome = context.infer_outcome(expr, expected);
    context.retry_generic_arguments = retry;
    outcome
}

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
