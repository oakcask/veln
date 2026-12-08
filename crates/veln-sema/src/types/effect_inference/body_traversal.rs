use super::*;

pub(super) fn visit_function_body_expressions(
    function: &Function,
    context: &FunctionEffectContext<'_>,
    track_handled_effects: bool,
    mut visit: impl FnMut(&Expr, &ExprEffectContext<'_>, &ActiveHandledEffects, Option<&Type>),
) {
    let mut bindings = function_parameter_bindings(function);
    let type_parameters = TypeParameterIdentityContext::for_function(function);
    for binding in bindings.iter_mut() {
        binding.ty = canonicalize_private_annotation_type(
            std::mem::replace(&mut binding.ty, Type::Unknown),
            context.uses,
            function.module_name.as_deref(),
            function.package_name.as_deref(),
            context.adts,
            Some(&type_parameters),
        );
        canonicalize_binding_effects(
            &mut binding.ty,
            function.module_name.as_deref(),
            function.package_name.as_deref(),
            context,
        );
    }
    let mut return_type = canonicalize_private_annotation_type(
        parse_type_or_unknown(function.return_type.as_deref()),
        context.uses,
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        context.adts,
        Some(&type_parameters),
    );
    canonicalize_binding_effects(
        &mut return_type,
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        context,
    );
    let mut handled_effects = ActiveHandledEffects::default();
    visit_effect_body_expressions(
        &function.body,
        Some(&return_type),
        function.module_name.as_deref(),
        function.package_name.as_deref(),
        context,
        &mut bindings,
        &mut handled_effects,
        track_handled_effects,
        &mut visit,
    );
}

#[allow(clippy::too_many_arguments)]
fn visit_effect_body_expressions(
    body: &[veln_ast::BodyLine],
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    handled_effects: &mut ActiveHandledEffects,
    track_handled_effects: bool,
    visit: &mut impl FnMut(&Expr, &ExprEffectContext<'_>, &ActiveHandledEffects, Option<&Type>),
) {
    for (index, line) in body.iter().enumerate() {
        match &line.kind {
            BodyLineKind::Let {
                pattern,
                annotation,
                expr,
                ..
            } => {
                visit_effect_initializer(
                    pattern,
                    annotation,
                    expr,
                    (current_module, current_package),
                    context,
                    bindings,
                    |expr, expected, bindings| {
                        visit_effect_expr(
                            expr,
                            expected,
                            current_module,
                            current_package,
                            context,
                            bindings,
                            handled_effects,
                            track_handled_effects,
                            visit,
                        );
                    },
                );
            }
            BodyLineKind::Expr { expr } => {
                visit_effect_expr(
                    expr,
                    (index + 1 == body.len()).then_some(expected).flatten(),
                    current_module,
                    current_package,
                    context,
                    bindings,
                    handled_effects,
                    track_handled_effects,
                    visit,
                );
            }
            BodyLineKind::Defer { body, .. } => {
                let binding_count = bindings.len();
                record_scoped_binding_count(bindings);
                visit_effect_body_expressions(
                    body,
                    None,
                    current_module,
                    current_package,
                    context,
                    bindings,
                    handled_effects,
                    track_handled_effects,
                    visit,
                );
                bindings.truncate(binding_count);
            }
        }
    }
}

// Resolve the initializer before publishing its bindings. Scheme retention,
// monotype alias groups, and bound rows all belong to this binding boundary.
fn visit_effect_initializer(
    pattern: &veln_ast::Pattern,
    annotation: &Option<String>,
    expr: &Expr,
    location: (Option<&str>, Option<&str>),
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    mut visit: impl FnMut(&Expr, Option<&Type>, &mut PrivateBindings),
) {
    let (current_module, current_package) = location;
    let mut ty = canonicalize_private_annotation_type(
        parse_type_or_unknown(annotation.as_deref()),
        context.uses,
        current_module,
        current_package,
        context.adts,
        None,
    );
    canonicalize_binding_effects(&mut ty, current_module, current_package, context);
    let alias_source = matches!(pattern.kind, PatternKind::Binding(_))
        .then(|| bindings.transparent_local_index(expr))
        .flatten();
    let (call_bound_effect_row, scheme) = {
        let expr_context = context.expression_context(current_module, current_package, bindings);
        (
            call_bound_effect_row_for_expr(expr, &expr_context),
            initializer_scheme(pattern, annotation.as_deref(), expr, &expr_context),
        )
    };
    visit(expr, annotation.as_ref().map(|_| &ty), bindings);
    // The evaluated initializer may have completed an outer monotype. Save
    // its result under that committed state, not the pre-visit recovery shape.
    if ty == Type::Unknown
        && let Some(initializer_type) = value_type_for_effect_expr(
            expr,
            &context.expression_context(current_module, current_package, bindings),
        )
    {
        ty = initializer_type;
    }
    canonicalize_binding_effects(&mut ty, current_module, current_package, context);
    bindings.match_refinements.prepare_module_root(
        expr,
        Some(context.value_environment),
        current_module,
        current_package,
    );
    let module_alias = (matches!(pattern.kind, PatternKind::Binding(_))
        && matches!(&expr.kind, ExprKind::NamePath { segments, .. } if segments.len() > 1))
    .then(|| bindings.match_refinements.stable_place(expr))
    .flatten();
    let binding_count = bindings.len();
    collect_pattern_bindings(pattern, &ty, bindings);
    if bindings.len() > binding_count {
        bindings.link_monotype_alias(binding_count, alias_source);
        if let Some(place) = module_alias
            && bindings
                .match_refinements
                .feasible_type(place, bindings)
                .is_some_and(|source| {
                    crate::type_relations::is_assignable_with_registry(&ty, source, context.adts)
                })
        {
            bindings.link_match_refinement_alias(binding_count, place);
        }
    }
    if matches!(pattern.kind, PatternKind::Binding(_))
        && let Some(binding) = bindings.get_mut(binding_count)
    {
        binding.call_bound_effect_row = call_bound_effect_row;
        binding.generic_scheme = scheme;
    }
}

// Only transparent, unannotated single-name initializers retain a declaration
// scheme. Query it before visiting nested regions or publishing the binding.
fn initializer_scheme(
    pattern: &veln_ast::Pattern,
    annotation: Option<&str>,
    expr: &Expr,
    context: &ExprEffectContext<'_>,
) -> Option<std::sync::Arc<FunctionSignature>> {
    if annotation.is_some() || !matches!(pattern.kind, PatternKind::Binding(_)) {
        return None;
    }
    let EffectValueType::Function(function) = effect_value_type_for_expr(expr, context)? else {
        return None;
    };
    context
        .explicit_calls
        .supports_scheme(function)
        .then(|| std::sync::Arc::new(function.clone()))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn visit_effect_expr(
    expr: &Expr,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    handled_effects: &mut ActiveHandledEffects,
    track_handled_effects: bool,
    visit: &mut impl FnMut(&Expr, &ExprEffectContext<'_>, &ActiveHandledEffects, Option<&Type>),
) {
    // Child regions can complete outer monotypes. Keep that progress scoped
    // to this evaluated expression until its enclosing invocation is accepted.
    bindings.begin_inference_transaction();
    let expr_context = context.expression_context(current_module, current_package, bindings);
    visit(expr, &expr_context, handled_effects, expected);
    // Index only the paths to separately checked lexical regions. Calls on
    // other paths need no second instance query just to visit their children.
    let mut region_nodes = HashSet::new();
    index_nested_effect_regions(expr, &mut region_nodes);
    visit_nested_effect_regions(
        expr,
        &region_nodes,
        expected,
        current_module,
        current_package,
        context,
        bindings,
        handled_effects,
        track_handled_effects,
        visit,
    );
    let validate_completed = bindings.inference_transaction_has_changes();
    if complete_effect_expression_bindings(
        expr,
        expected,
        current_module,
        current_package,
        context.uses,
        bindings,
        context.argument_types,
        context.functions,
        context.explicit_calls,
        context.adts,
        validate_completed,
        EffectArgumentDeclarations {
            value_environment: context.value_environment,
            functions: crate::types::effect_call_resolution::EffectFunctionResolver::new(
                &context.expression_context(
                    current_module,
                    current_package,
                    &PrivateBindings::without_builtin(Vec::new()),
                ),
            ),
            effects: context.user_effects,
            handlers: context.handlers,
            companion_access_targets: context.companion_effect_access_targets,
        },
    ) {
        bindings.commit_inference_transaction();
    } else {
        bindings.rollback_inference_transaction();
    }
}

fn index_nested_effect_regions(expr: &Expr, nodes: &mut HashSet<veln_ast::NodeId>) -> bool {
    let mut contains_region = matches!(
        expr.kind,
        ExprKind::Begin { .. } | ExprKind::BranchBody { .. }
    );
    let lexical_boundary = contains_region;
    contains_region |= matches!(expr.kind, ExprKind::Handle { .. });
    if !lexical_boundary {
        expr.for_each_child(&mut |child| {
            contains_region |= index_nested_effect_regions(child, nodes);
        });
    }
    if contains_region {
        nodes.insert(expr.node_id);
    }
    contains_region
}

#[allow(clippy::too_many_arguments)]
fn visit_nested_effect_regions(
    expr: &Expr,
    region_nodes: &HashSet<veln_ast::NodeId>,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    handled_effects: &mut ActiveHandledEffects,
    track_handled_effects: bool,
    visit: &mut impl FnMut(&Expr, &ExprEffectContext<'_>, &ActiveHandledEffects, Option<&Type>),
) {
    if !region_nodes.contains(&expr.node_id) {
        return;
    }
    match &expr.kind {
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
            let binding_count = bindings.len();
            record_scoped_binding_count(bindings);
            visit_effect_body_expressions(
                body,
                expected,
                current_module,
                current_package,
                context,
                bindings,
                handled_effects,
                track_handled_effects,
                visit,
            );
            bindings.truncate(binding_count);
        }
        ExprKind::Handle { body, entries } => {
            visit_handler_effect_regions(
                body,
                entries,
                region_nodes,
                expected,
                current_module,
                current_package,
                context,
                bindings,
                handled_effects,
                track_handled_effects,
                visit,
            );
        }
        ExprKind::Match { scrutinee, arms } => {
            visit_pattern_effect_regions(
                scrutinee,
                arms,
                expected,
                (current_module, current_package),
                context,
                bindings,
                |child, child_expected, bindings| {
                    visit_nested_effect_regions(
                        child,
                        region_nodes,
                        child_expected,
                        current_module,
                        current_package,
                        context,
                        bindings,
                        handled_effects,
                        track_handled_effects,
                        visit,
                    );
                },
            );
        }
        _ => {
            let expr_context =
                context.expression_context(current_module, current_package, bindings);
            let call = effect_region_call_context(expr, expected, &expr_context);
            if let Some(call) = &call {
                // Share admitted completion with the expression collector,
                // scoped to this expression. A rejected call may still supply
                // known parameters, but complete_bindings then does nothing.
                call.complete_bindings(bindings);
            }
            let mut visit_child = |child: &Expr, child_expected: Option<&Type>| {
                visit_nested_effect_regions(
                    child,
                    region_nodes,
                    child_expected,
                    current_module,
                    current_package,
                    context,
                    bindings,
                    handled_effects,
                    track_handled_effects,
                    visit,
                );
                false
            };
            visit_effect_region_children(
                expr,
                expected,
                call.as_ref().map(|call| call.params.as_slice()),
                &mut visit_child,
            );
        }
    }
}

// Handler construction is evaluated before each entry becomes active. Keep
// its completion and ordered effect stack separate from expression dispatch.
#[allow(clippy::too_many_arguments)]
fn visit_handler_effect_regions(
    body: &Expr,
    entries: &[veln_ast::HandlerApplication],
    region_nodes: &HashSet<veln_ast::NodeId>,
    expected: Option<&Type>,
    current_module: Option<&str>,
    current_package: Option<&str>,
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    handled_effects: &mut ActiveHandledEffects,
    track_handled_effects: bool,
    visit: &mut impl FnMut(&Expr, &ExprEffectContext<'_>, &ActiveHandledEffects, Option<&Type>),
) {
    let handled_effect_count = handled_effects.len();
    for entry in entries {
        let expr_context = context.expression_context(current_module, current_package, bindings);
        let call = effect_handler_context(entry, &expr_context);
        if let Some(call) = &call {
            call.complete_bindings(bindings);
        }
        for (index, arg) in entry.args.iter().enumerate() {
            visit_nested_effect_regions(
                arg,
                region_nodes,
                call.as_ref().and_then(|call| call.params.get(index)),
                current_module,
                current_package,
                context,
                bindings,
                handled_effects,
                track_handled_effects,
                visit,
            );
        }
        if track_handled_effects {
            let expr_context =
                context.expression_context(current_module, current_package, bindings);
            if let Some(handler) = handler_for_path(&entry.handler, &expr_context) {
                #[cfg(test)]
                effect_inference_counters::record_handled_effect_stack_work(1);
                handled_effects.push(handler.effect.clone());
            }
        }
    }
    visit_nested_effect_regions(
        body,
        region_nodes,
        expected,
        current_module,
        current_package,
        context,
        bindings,
        handled_effects,
        track_handled_effects,
        visit,
    );
    handled_effects.truncate(handled_effect_count);
}

// Pattern payloads introduce arm-local monotypes, independently of the
// argument-context routing and handler scopes managed by the region visitor.
fn visit_pattern_effect_regions(
    scrutinee: &Expr,
    arms: &[veln_ast::MatchArm],
    expected: Option<&Type>,
    location: (Option<&str>, Option<&str>),
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    mut visit: impl FnMut(&Expr, Option<&Type>, &mut PrivateBindings),
) {
    let (current_module, current_package) = location;
    let expr_context = context.expression_context(current_module, current_package, bindings);
    let input = effect_match_scrutinee_context(scrutinee, arms, &expr_context);
    let scrutinee_type = input
        .as_ref()
        .and_then(|input| input.params.first())
        .cloned()
        .or_else(|| value_type_for_effect_expr(scrutinee, &expr_context))
        .unwrap_or(Type::Unknown);
    if let Some(input) = &input {
        input.complete_bindings(bindings);
    }
    visit(
        scrutinee,
        input.as_ref().and_then(|input| input.params.first()),
        bindings,
    );
    bindings.match_refinements.prepare_module_root(
        scrutinee,
        Some(context.value_environment),
        current_module,
        current_package,
    );
    let mut scope = PrivateMatchScope::new(
        scrutinee,
        scrutinee_type,
        bindings,
        current_module,
        context.adts,
    );
    for arm in arms {
        let binding_count = bindings.len();
        let frames = bindings.match_refinements.frame_count();
        scope.bind_arm(
            &arm.pattern,
            bindings,
            current_module,
            context.uses,
            context.adts,
        );
        visit(&arm.expr, expected, bindings);
        bindings.match_refinements.restore(frames);
        bindings.truncate(binding_count);
    }
}

// Resolve argument context and admitted completion independently of region scopes.
fn effect_region_call_context(
    expr: &Expr,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    if let ExprKind::SchemaEncode { schema, value } = &expr.kind {
        effect_schema_encode_context(schema, value, context)
    } else if let ExprKind::Perform {
        effect,
        operation,
        args,
        ..
    } = &expr.kind
    {
        effect_perform_context(effect, operation, args, context)
    } else {
        effect_region_call_arguments(expr).and_then(|(callee, args)| {
            super::super::expression_effects::effect_call_context(callee, args, expected, context)
        })
    }
}

// Normalize supported pipelines in collector order without managing lexical scopes.
fn effect_region_call_arguments(expr: &Expr) -> Option<(&Expr, EffectCallArguments<'_>)> {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            Some((callee.as_ref(), EffectCallArguments::positional(args)))
        }
        ExprKind::Binary {
            op: veln_ast::BinaryOp::PipeGreater,
            left,
            right,
        } => match &right.kind {
            ExprKind::Call { callee, args } if matches!(callee.kind, ExprKind::NamePath { .. }) => {
                Some((
                    callee.as_ref(),
                    EffectCallArguments {
                        piped: Some(left),
                        positional: args,
                    },
                ))
            }
            _ => None,
        },
        _ => None,
    }
}

// Route expression contexts separately from lexical binding and handler scopes.
fn visit_effect_region_children(
    expr: &Expr,
    expected: Option<&Type>,
    call_params: Option<&[Type]>,
    mut visit: impl FnMut(&Expr, Option<&Type>) -> bool,
) {
    match &expr.kind {
        ExprKind::SchemaEncode { value, .. } => {
            visit(value, call_params.and_then(|params| params.first()));
        }
        ExprKind::Perform { args, .. } => {
            for (index, arg) in args.iter().enumerate() {
                visit(arg, call_params.and_then(|params| params.get(index)));
            }
        }
        ExprKind::Call { callee, args } => {
            visit(callee, None);
            for (index, argument) in args.iter().enumerate() {
                visit(argument, call_params.and_then(|params| params.get(index)));
            }
        }
        ExprKind::Binary {
            op: veln_ast::BinaryOp::PipeGreater,
            left,
            right,
        } if matches!(&right.kind, ExprKind::Call { callee, .. }
            if matches!(callee.kind, ExprKind::NamePath { .. })) =>
        {
            let ExprKind::Call { callee, args } = &right.kind else {
                unreachable!()
            };
            visit(left, call_params.and_then(|params| params.first()));
            visit(callee, None);
            for (index, argument) in args.iter().enumerate() {
                visit(
                    argument,
                    call_params.and_then(|params| params.get(index + 1)),
                );
            }
        }
        ExprKind::TypeApply { .. } | ExprKind::Binary { .. } => {
            expr.for_each_child(&mut |child| {
                visit(child, None);
            });
        }
        _ => {
            any_private_constraint_child(expr, expected, &mut visit);
        }
    }
}

#[derive(Default)]
pub(super) struct ActiveHandledEffects {
    stack: Vec<String>,
    ref_counts: HashMap<String, usize>,
}

impl ActiveHandledEffects {
    pub(super) fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.stack.len()
    }

    pub(super) fn contains(&self, effect: &str) -> bool {
        #[cfg(test)]
        effect_inference_counters::record_handled_effect_membership_work();
        self.ref_counts.contains_key(effect)
    }

    pub(super) fn push(&mut self, effect: String) {
        *self.ref_counts.entry(effect.clone()).or_default() += 1;
        self.stack.push(effect);
    }

    pub(super) fn truncate(&mut self, len: usize) {
        while self.stack.len() > len {
            let effect = self.stack.pop().expect("handled effect stack is non-empty");
            let count = self
                .ref_counts
                .get_mut(&effect)
                .expect("handled effect ref count exists");
            *count -= 1;
            if *count == 0 {
                self.ref_counts.remove(&effect);
            }
        }
    }
}

fn canonicalize_binding_effects(
    ty: &mut Type,
    current_module: Option<&str>,
    current_package: Option<&str>,
    context: &FunctionEffectContext<'_>,
) {
    match ty {
        Type::Named { args, .. } | Type::VariantRefinement { args, .. } => {
            for arg in args {
                canonicalize_binding_effects(arg, current_module, current_package, context);
            }
        }
        Type::Record(fields) => {
            for (_, field) in fields {
                canonicalize_binding_effects(field, current_module, current_package, context);
            }
        }
        Type::Function {
            params,
            variadic,
            return_type,
            effects,
        } => {
            for param in params {
                canonicalize_binding_effects(param, current_module, current_package, context);
            }
            if let Some(variadic) = variadic {
                canonicalize_binding_effects(variadic, current_module, current_package, context);
            }
            canonicalize_binding_effects(return_type, current_module, current_package, context);
            for effect in effects {
                let segments = effect.split("::").map(str::to_string).collect::<Vec<_>>();
                if let Some(canonical) = canonical_user_effect_label(
                    &segments,
                    context.uses,
                    current_module,
                    current_package,
                    context.user_effects,
                    context.companion_effect_access_targets,
                ) {
                    *effect = canonical;
                }
            }
        }
        Type::Unknown => {}
    }
}
