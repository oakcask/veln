use super::*;

pub(super) fn collect_private_handler_effects(
    handler: &HandlerSignature,
    context: &HandlerEffectContext<'_>,
) -> Vec<String> {
    #[cfg(test)]
    effect_inference_counters::record_handler_operation_clause_evaluation();
    let Some(decl) = context.module.handlers.iter().find(|decl| {
        decl.name.as_deref() == Some(handler.name.as_str())
            && decl.module_name == handler.module_name
            && decl.package_name == handler.package_name
    }) else {
        return Vec::new();
    };
    let Some(effect) = context
        .user_effects
        .iter()
        .find(|effect| effect.qualified_name == handler.effect)
    else {
        return Vec::new();
    };
    let function_context = context.function_context();
    decl.operation_clauses
        .iter()
        .filter_map(|clause| {
            let operation_name = clause.operation.as_deref()?;
            let operation = effect
                .operations
                .iter()
                .find(|operation| operation.name == operation_name)?;
            Some(collect_handler_clause_effects(
                decl,
                handler,
                clause,
                operation,
                &function_context,
            ))
        })
        .flatten()
        .collect()
}

fn collect_handler_clause_effects(
    declaration: &HandlerDecl,
    handler: &HandlerSignature,
    clause: &veln_ast::HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
    context: &FunctionEffectContext<'_>,
) -> Vec<String> {
    let mut inferred = Vec::new();
    let mut bindings = handler_operation_bindings(declaration, handler, clause, operation);
    let mut handled_effects = ActiveHandledEffects::default();
    visit_effect_expr(
        &clause.body,
        Some(&operation.return_type),
        handler.module_name.as_deref(),
        handler.package_name.as_deref(),
        context,
        &mut bindings,
        &mut handled_effects,
        true,
        &mut |expr, expr_context, handled_effects, expected| {
            let before = inferred.len();
            collect_expr_effects(expr, expected, expr_context, &mut inferred);
            if !handled_effects.is_empty() {
                let retained = inferred
                    .drain(before..)
                    .filter(|effect| !handled_effects.contains(effect))
                    .collect::<Vec<_>>();
                inferred.extend(retained);
            }
        },
    );
    inferred
}

fn handler_operation_bindings(
    declaration: &HandlerDecl,
    handler: &HandlerSignature,
    clause: &veln_ast::HandlerOperationClauseDecl,
    operation: &EffectOperationSignature,
) -> PrivateBindings {
    let mut bindings = handler_parameter_bindings(declaration, handler);
    // Match the synthetic caller used by recursive grouping and body checking,
    // without rebuilding its AST or changing this traversal's capture state.
    bindings.set_monomorphic_caller((
        declaration.package_name.clone(),
        declaration.module_name.clone(),
        crate::types::signatures::synthetic_handler_clause_function_name(
            declaration.name.as_deref().unwrap_or("missing"),
            &operation.name,
        ),
    ));
    bindings.extend(
        clause
            .params
            .iter()
            .enumerate()
            .filter(|(_, param)| valid_value_binding_name(&param.name))
            .map(|(index, param)| {
                Binding::new(
                    param.name.clone(),
                    operation
                        .params
                        .get(index)
                        .cloned()
                        .unwrap_or(Type::Unknown),
                )
            }),
    );
    bindings
}

pub(super) fn handler_parameter_bindings(
    declaration: &HandlerDecl,
    signature: &HandlerSignature,
) -> PrivateBindings {
    PrivateBindings::without_builtin(
        declaration
            .params
            .iter()
            .enumerate()
            .filter(|(_, param)| valid_value_binding_name(&param.name))
            .map(|(index, param)| {
                Binding::new(
                    param.name.clone(),
                    signature
                        .params
                        .get(index)
                        .cloned()
                        .unwrap_or(Type::Unknown),
                )
            })
            .collect(),
    )
}
