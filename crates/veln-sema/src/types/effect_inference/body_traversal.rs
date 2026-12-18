use super::*;

mod binding_admission;

use binding_admission::{canonicalize_binding_effects, visit_effect_initializer};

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
                bindings.prepare_defer_body(body);
                bindings.begin_defer_capture();
                let binding_count = bindings.len();
                record_scoped_binding_count(bindings);
                let deferred_context = FunctionEffectContext {
                    in_defer: true,
                    ..*context
                };
                visit_effect_body_expressions(
                    body,
                    None,
                    current_module,
                    current_package,
                    &deferred_context,
                    bindings,
                    handled_effects,
                    track_handled_effects,
                    visit,
                );
                bindings.truncate(binding_count);
                bindings.end_defer_capture();
            }
        }
    }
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
        &mut Default::default(),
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
            in_defer: context.in_defer,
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
    lexical: &mut crate::operator_rules::LexicalNumericShapes,
) {
    if !region_nodes.contains(&expr.node_id) {
        return;
    }
    let previous = lexical.enter(expr, |name| {
        bindings
            .visible_index(name)
            .map(|index| bindings[index].ty.clone())
    });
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
                lexical,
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
                        lexical,
                    );
                },
            );
        }
        _ => {
            let expr_context =
                context.expression_context(current_module, current_package, bindings);
            let operand =
                effect_operator_operand_type(expr, expected, &expr_context, Some(lexical));
            let call = effect_region_call_context(expr, expected, &expr_context);
            if let Some(call) = &call {
                call.complete_bindings(bindings);
            }
            visit_effect_region_children(
                expr,
                expected,
                call.as_ref().map(|call| call.params().as_slice()),
                operand.as_ref(),
                |child, child_expected, argument_index| {
                    if !region_nodes.contains(&child.node_id) {
                        return false;
                    }
                    let mut visit_child =
                        |bindings: &mut PrivateBindings, child_expected: Option<&Type>| {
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
                                lexical,
                            );
                        };
                    if let Some((call, index)) = call.as_ref().zip(argument_index) {
                        call.visit_argument_region(index, bindings, visit_child);
                    } else {
                        visit_child(bindings, child_expected);
                    }
                    false
                },
            );
        }
    }
    if let Some(previous) = previous {
        *lexical = *previous;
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
    lexical: &mut crate::operator_rules::LexicalNumericShapes,
) {
    let handled_effect_count = handled_effects.len();
    for entry in entries {
        let handler = expression_effects::handler_for_path_in_owner(
            &entry.handler,
            context.uses,
            current_module,
            current_package,
            context.handlers,
            context.companion_effect_access_targets,
        );
        let expr_context = context.expression_context(current_module, current_package, bindings);
        let call = handler
            .and_then(|handler| check_effect_handler_arguments(handler, entry, &expr_context));
        let handled_effect = handler
            .filter(|_| {
                track_handled_effects
                    && !call
                        .as_ref()
                        .is_some_and(EffectCallContext::refuses_divisor)
            })
            .map(|h| h.effect.clone());
        bindings.begin_inference_transaction();
        if let Some(call) = &call {
            call.complete_bindings(bindings);
        }
        for (index, arg) in entry.args.iter().enumerate() {
            if !region_nodes.contains(&arg.node_id) {
                continue;
            }
            let mut visit_arg = |bindings: &mut PrivateBindings, expected: Option<&Type>| {
                visit_nested_effect_regions(
                    arg,
                    region_nodes,
                    expected,
                    current_module,
                    current_package,
                    context,
                    bindings,
                    handled_effects,
                    track_handled_effects,
                    visit,
                    lexical,
                );
            };
            if let Some(call) = &call {
                call.visit_argument_region(index, bindings, visit_arg);
            } else {
                visit_arg(bindings, None);
            }
        }
        if call.as_ref().is_some_and(EffectCallContext::is_admitted) {
            bindings.commit_inference_transaction();
        } else {
            // Nested argument regions may complete an outer local. The
            // rejected construction cannot publish that completion to a
            // following handler entry (irrespective of effect recovery).
            bindings.rollback_inference_transaction();
        }
        if let Some(effect) = handled_effect {
            #[cfg(test)]
            effect_inference_counters::record_handled_effect_stack_work(1);
            handled_effects.push(effect);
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
        lexical,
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
    let result_facts = result_facts_for_effect_expr(
        scrutinee,
        input.as_ref().and_then(|input| input.params().first()),
        &context.expression_context(current_module, current_package, bindings),
    );
    let scrutinee_type = input
        .as_ref()
        .and_then(|input| input.params().first())
        .cloned()
        .or_else(|| value_type_for_effect_expr(scrutinee, &expr_context))
        .unwrap_or_else(|| result_facts.ty.clone());
    if let Some(input) = &input {
        input.complete_bindings(bindings);
    }
    visit(
        scrutinee,
        input.as_ref().and_then(|input| input.params().first()),
        bindings,
    );
    bindings.match_refinements.prepare_module_root(
        scrutinee,
        Some(context.value_environment),
        current_module,
        current_package,
    );
    let mut scope = result_facts.with_match_scope(PrivateMatchScope::new(
        scrutinee,
        scrutinee_type,
        bindings,
        current_module,
        context.adts,
    ));
    visit_pattern_effect_arms(
        arms,
        expected,
        current_module,
        context,
        bindings,
        &mut scope,
        visit,
    );
}

fn visit_pattern_effect_arms(
    arms: &[veln_ast::MatchArm],
    expected: Option<&Type>,
    current_module: Option<&str>,
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    scope: &mut PrivateMatchScope,
    mut visit: impl FnMut(&Expr, Option<&Type>, &mut PrivateBindings),
) {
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
    operand: Option<&Type>,
    mut visit: impl FnMut(&Expr, Option<&Type>, Option<usize>) -> bool,
) {
    match &expr.kind {
        ExprKind::SchemaEncode { value, .. } => {
            visit(
                value,
                call_params.and_then(|params| params.first()),
                Some(0),
            );
        }
        ExprKind::Perform { args, .. } => {
            visit_effect_region_arguments(args, call_params, 0, &mut visit);
        }
        ExprKind::Call { callee, args } => {
            visit(callee, None, None);
            visit_effect_region_arguments(args, call_params, 0, &mut visit);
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
            visit(left, call_params.and_then(|params| params.first()), Some(0));
            visit(callee, None, None);
            visit_effect_region_arguments(args, call_params, 1, &mut visit);
        }
        ExprKind::Binary { left, right, .. } => {
            visit(
                left,
                crate::operator_rules::operand_expected_type(left, operand),
                None,
            );
            visit(
                right,
                crate::operator_rules::operand_expected_type(right, operand),
                None,
            );
        }
        ExprKind::Prefix { expr: inner, .. } => {
            visit(
                inner,
                crate::operator_rules::operand_expected_type(inner, operand),
                None,
            );
        }
        ExprKind::TypeApply { .. } => {
            expr.for_each_child(&mut |child| {
                visit(child, None, None);
            });
        }
        _ => {
            any_private_constraint_child(expr, expected, &mut |child, expected| {
                visit(child, expected, None)
            });
        }
    }
}

// A pipeline has already visited parameter zero; all other calls start there.
fn visit_effect_region_arguments(
    args: &[Expr],
    call_params: Option<&[Type]>,
    offset: usize,
    visit: &mut impl FnMut(&Expr, Option<&Type>, Option<usize>) -> bool,
) {
    for (index, argument) in args.iter().enumerate() {
        visit(
            argument,
            call_params.and_then(|params| params.get(index + offset)),
            Some(index + offset),
        );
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
