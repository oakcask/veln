use super::*;

// Contextual child queries share argument completion, but rejected calls
// keep any writes local to the argument being visited.
#[allow(clippy::too_many_arguments)]
pub(super) fn visit_contextual_regions(
    expr: &Expr,
    region_nodes: &HashSet<veln_ast::NodeId>,
    expected: Option<&Type>,
    (current_module, current_package): (Option<&str>, Option<&str>),
    context: &FunctionEffectContext<'_>,
    bindings: &mut PrivateBindings,
    lexical: &mut crate::operator_rules::LexicalNumericShapes,
    mut visit: impl FnMut(
        &Expr,
        Option<&Type>,
        &mut PrivateBindings,
        &mut crate::operator_rules::LexicalNumericShapes,
    ),
) {
    let expr_context = context.expression_context(current_module, current_package, bindings);
    let operand = effect_operator_operand_type(expr, expected, &expr_context, Some(lexical));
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
            if let Some((call, index)) = call.as_ref().zip(argument_index) {
                call.visit_argument_region(index, bindings, |bindings, expected| {
                    visit(child, expected, bindings, lexical)
                });
            } else {
                visit(child, child_expected, bindings, lexical);
            }
            false
        },
    );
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
            crate::types::expression_effects::effect_call_context(callee, args, expected, context)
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
