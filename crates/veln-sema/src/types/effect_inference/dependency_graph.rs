use super::*;

pub(super) fn effect_dependency_graph(
    module: &SurfaceModule,
    context: &FunctionEffectContext<'_>,
) -> EffectDependencyGraph {
    let module_private_handlers = module
        .handlers
        .iter()
        .filter(|handler| handler.visibility != Visibility::Public)
        .filter_map(|handler| {
            let name = handler.name.as_deref()?;
            Some((
                handler.package_name.clone(),
                handler.module_name.clone(),
                name.to_string(),
            ))
        })
        .collect::<BTreeSet<_>>();
    let mut graph = EffectDependencyGraph::new();
    for function in module
        .functions
        .iter()
        .filter(|function| function.kind == FunctionKind::Function)
    {
        insert_function_effect_dependencies(&mut graph, function, context);
    }
    for handler in context
        .handlers
        .iter()
        .filter(|handler| handler.visibility != Visibility::Public)
        .filter(|handler| {
            module_private_handlers.contains(&(
                handler.package_name.clone(),
                handler.module_name.clone(),
                handler.name.clone(),
            ))
        })
    {
        insert_handler_effect_dependencies(&mut graph, handler, module, context);
    }
    graph
}

fn insert_function_effect_dependencies(
    graph: &mut EffectDependencyGraph,
    function: &Function,
    context: &FunctionEffectContext<'_>,
) {
    let Some(name) = &function.name else {
        return;
    };
    #[cfg(test)]
    effect_inference_counters::record_dependency_discovery_scan();
    let node = EffectDependencyNode::Function((
        function.package_name.clone(),
        function.module_name.clone(),
        name.clone(),
    ));
    graph.insert_node(node.clone());
    for dependency in function_effect_dependencies(function, context) {
        graph.insert_dependency(dependency, node.clone());
    }
}

fn insert_handler_effect_dependencies(
    graph: &mut EffectDependencyGraph,
    handler: &HandlerSignature,
    module: &SurfaceModule,
    context: &FunctionEffectContext<'_>,
) {
    #[cfg(test)]
    effect_inference_counters::record_dependency_discovery_scan();
    let node = EffectDependencyNode::PrivateHandler((
        handler.package_name.clone(),
        handler.module_name.clone(),
        handler.name.clone(),
    ));
    graph.insert_node(node.clone());
    let Some(decl) = module.handlers.iter().find(|decl| {
        decl.name.as_deref() == Some(handler.name.as_str())
            && decl.module_name == handler.module_name
            && decl.package_name == handler.package_name
    }) else {
        return;
    };
    let mut bindings = handler_parameter_bindings(decl, handler);
    for clause in &decl.operation_clauses {
        let dependencies =
            handler_clause_effect_dependencies(clause, handler, context, &mut bindings);
        for dependency in dependencies {
            graph.insert_dependency(dependency, node.clone());
        }
    }
}

fn handler_clause_effect_dependencies(
    clause: &veln_ast::HandlerOperationClauseDecl,
    handler: &HandlerSignature,
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
) -> BTreeSet<EffectDependencyNode> {
    let binding_count = bindings.len();
    bindings.extend(
        clause
            .params
            .iter()
            .filter(|param| valid_value_binding_name(&param.name))
            .map(|param| Binding::new(param.name.clone(), Type::Unknown)),
    );
    let mut dependencies = BTreeSet::new();
    let mut handled_effects = ActiveHandledEffects::default();
    visit_effect_expr(
        &clause.body,
        None,
        handler.module_name.as_deref(),
        handler.package_name.as_deref(),
        context,
        bindings,
        &mut handled_effects,
        false,
        &mut |expr, expr_context, _, _| {
            collect_expr_effect_dependencies(expr, expr_context, &mut dependencies);
        },
    );
    bindings.truncate(binding_count);
    dependencies
}
