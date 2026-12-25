use super::*;

// Both expression and lexical-region effect traversals use the body's operand
// context. These read-only shape queries select context, not invocation effects.
pub(in crate::types) fn effect_operator_operand_type(
    expr: &Expr,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
    lexical: Option<&crate::operator_rules::LexicalNumericShapes>,
) -> Option<Type> {
    let ordered = lexical.is_some_and(|shapes| shapes.needs_ordered_discovery(&[expr]));
    let may_reorder =
        !ordered && !context.in_defer && context.bindings.defer_capture_boundary().is_none();
    crate::operator_rules::operator_operand_type(
        expr,
        expected,
        may_reorder,
        |expr| {
            numeric_argument_types(context).numeric_syntax.shape(
                expr,
                context.current_module,
                context.current_package,
            )
        },
        |operand| {
            if ordered
                && let Some(ty) = lexical.and_then(|shapes| {
                    shapes.shape_in_source_order(operand, |leaf| {
                        Some(effect_numeric_operand_shape(leaf, context))
                    })
                })
            {
                return Some(ty);
            }
            if let Some(ty) = lexical.and_then(|shapes| {
                shapes.shape_with_stable_leaves(operand, |leaf| {
                    effect_stable_numeric_leaf_shape(leaf, context)
                })
            }) {
                return Some(ty);
            }
            Some(effect_numeric_operand_shape_cached(
                operand,
                context,
                lexical.map(|shapes| shapes.fallback_cache()),
            ))
        },
    )
}

// Shape only: callers still perform ordinary argument admission and effects.
fn effect_numeric_operand_shape(operand: &Expr, context: &ExprEffectContext<'_>) -> Type {
    effect_numeric_operand_shape_cached(operand, context, None)
}

fn effect_numeric_operand_shape_cached(
    operand: &Expr,
    context: &ExprEffectContext<'_>,
    mut cache: Option<std::cell::RefMut<'_, Option<Box<NumericShapeCache>>>>,
) -> Type {
    infer_effect_numeric_operand_shape(
        operand,
        context.current_module,
        context.current_package,
        context.uses,
        context.bindings,
        numeric_argument_types(context),
        context.adts,
        EffectArgumentDeclarations {
            in_defer: context.in_defer,
            in_http2_join_arguments: false,
            value_environment: context.value_environment,
            functions: EffectFunctionResolver::new(context),
            effects: context.user_effects,
            handlers: context.handlers,
            companion_access_targets: context.companion_effect_access_targets,
        },
        cache.as_deref_mut(),
    )
}

fn numeric_argument_types<'a>(context: &ExprEffectContext<'a>) -> &'a CheckedEffectArgumentTypes {
    context.argument_types.get_or_init(|| {
        CheckedEffectArgumentTypes::new(
            context
                .functions
                .iter()
                .map(crate::types::FunctionPublication::from),
            context.explicit_calls,
        )
    })
}

// A stable leaf query uses a detached snapshot, not admission state. The
// ordinary fallback retains source-order sharing of defer capture positions.
// Capture-independent structured leaves also use detached snapshots in defer.
// Colliding declarations and nested cleanups retain the ordered fallback; real
// traversal still records every source reference and checks every invocation.
fn effect_stable_numeric_leaf_shape(leaf: &Expr, context: &ExprEffectContext<'_>) -> Option<Type> {
    if (context.in_defer || context.bindings.defer_capture_boundary().is_some())
        && !crate::operator_rules::capture_independent_numeric_leaf(leaf, |name| {
            context.bindings.visible_index(name).is_some()
        })
    {
        return None;
    }
    let local = |name: &str| {
        context
            .bindings
            .visible_index(name)
            .map(|index| context.bindings[index].ty.clone())
    };
    if let ExprKind::NamePath { segments, .. } = &leaf.kind
        && let [name] = segments.as_slice()
    {
        return local(name);
    }
    let argument_types = numeric_argument_types(context);
    if let Some(ty) =
        argument_types
            .numeric_syntax
            .shape(leaf, context.current_module, context.current_package)
    {
        return Some(ty);
    }
    let mut bindings = referenced_private_bindings(leaf, context.bindings);
    bindings.detach_numeric_shape_captures();
    Some(crate::types::infer_numeric_operand_shape(
        leaf,
        None,
        context.current_module,
        context.current_package,
        context.uses,
        bindings,
        argument_types,
        context.adts,
        Some(EffectArgumentDeclarations {
            in_defer: context.in_defer,
            in_http2_join_arguments: false,
            value_environment: context.value_environment,
            functions: EffectFunctionResolver::new(context),
            effects: context.user_effects,
            handlers: context.handlers,
            companion_access_targets: context.companion_effect_access_targets,
        }),
        None,
    ))
}
