use super::effect_argument_types::{
    callable_argument_comparisons, checked_callable_row_substitutions,
    type_for_effect_call_argument,
};
use super::*;
use crate::effect_rows::{
    effect_row_in_type, instantiate_effect_rows_in_type, solve_call_bound_effect_row,
};

// Type queries and both effect traversals share constructor owner resolution,
// payload admission and concrete contexts. A constructor itself is pure.
pub(in crate::types) fn effect_constructor_call(
    callee: &Expr,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<(Type, EffectCallContext)> {
    let constructor = resolve_effect_constructor(callee, expected, context)?;
    if args.len() != constructor.variant.payload_fields.len() {
        return None;
    }
    let unknown_args = vec![Type::Unknown; constructor.descriptor.type_parameters.len()];
    let expected_args = crate::adt::unification::adt_args(expected, constructor.descriptor)
        .unwrap_or(&unknown_args);
    let EffectConstructorPayloads {
        mut actual_args,
        comparisons: payload_comparisons,
    } = effect_constructor_payloads(constructor, args, expected_args, context)?;
    let row_substitutions =
        checked_constructor_payload_rows(&payload_comparisons, expected, context)?;
    complete_constructor_type_args(&mut actual_args, expected_args);
    let result =
        crate::adt::type_operations::refined_constructed_type_from_args(constructor, &actual_args);
    let params = (0..args.len())
        .map(|index| {
            crate::adt::type_operations::payload_type_with_resolved_args(
                constructor,
                index,
                |index| actual_args[index].clone(),
            )
            .map(|ty| instantiate_effect_rows_in_type(&ty, &row_substitutions))
        })
        .collect::<Option<Vec<_>>>()?;
    let bindings = complete_constructor_bindings(args, &params, context)?;
    Some((
        result,
        EffectCallContext {
            params: params.into(),
            bindings,
        },
    ))
}

fn resolve_effect_constructor<'a>(
    callee: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'a>,
) -> Option<crate::adt::descriptors::AdtConstructor<'a>> {
    let segments = callee.callee_name_path()?;
    let constructor = if let Some(descriptor) = context
        .adts
        .descriptor_for_type_prefer_module(expected, context.current_module)
    {
        context.adts.constructor_for_descriptor(
            segments,
            descriptor,
            context.current_module,
            context.uses,
        )?
    } else {
        let crate::adt::registry::ConstructorLookup::Found(constructor) =
            context
                .adts
                .constructor(segments, context.current_module, context.uses)
        else {
            return None;
        };
        constructor
    };
    if matches!(segments, [name] if context.bindings.iter().any(|binding| binding.name == *name)) {
        return None;
    }
    Some(constructor)
}

fn complete_constructor_bindings(
    args: EffectCallArguments<'_>,
    params: &[Type],
    context: &ExprEffectContext<'_>,
) -> Option<Option<PrivateBindings>> {
    let arguments = args.iter().collect::<Vec<_>>();
    let mut bindings = incomplete_effect_call_bindings(&arguments, context.bindings);
    if let Some(bindings) = bindings.as_mut() {
        let comparisons =
            callable_argument_comparisons(params, None, None, &arguments, Some(bindings), context)?;
        checked_callable_row_substitutions(None, &comparisons, context.adts)?;
    }
    Some(bindings)
}

struct EffectConstructorPayloads {
    actual_args: Vec<Type>,
    comparisons: Vec<(Type, Type)>,
}

fn effect_constructor_payloads(
    constructor: crate::adt::descriptors::AdtConstructor<'_>,
    args: EffectCallArguments<'_>,
    expected_args: &[Type],
    context: &ExprEffectContext<'_>,
) -> Option<EffectConstructorPayloads> {
    let mut actual_args = vec![Type::Unknown; expected_args.len()];
    let mut payload_comparisons = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        let payload_expected = crate::adt::type_operations::payload_type_with_resolved_args(
            constructor,
            index,
            |type_index| expected_args[type_index].clone(),
        )?;
        let actual = type_for_effect_call_argument(arg, &payload_expected, context)?;
        crate::adt::type_operations::merge_type_args_from_payload(
            &mut actual_args,
            constructor,
            index,
            &actual,
        );
        payload_comparisons.push((payload_expected, actual));
    }
    Some(EffectConstructorPayloads {
        actual_args,
        comparisons: payload_comparisons,
    })
}

fn checked_constructor_payload_rows(
    payload_comparisons: &[(Type, Type)],
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<crate::effect_rows::EffectRowSubstitutions> {
    let call_bound_row = effect_row_in_type(expected);
    let row_substitutions = solve_call_bound_effect_row(
        call_bound_row.as_deref(),
        payload_comparisons
            .iter()
            .map(|(expected, actual)| (expected, actual)),
    );
    if payload_comparisons.iter().any(|(expected, actual)| {
        !crate::type_relations::is_assignable_with_registry(
            &instantiate_effect_rows_in_type(expected, &row_substitutions),
            actual,
            context.adts,
        )
    }) {
        return None;
    }
    Some(row_substitutions)
}

fn complete_constructor_type_args(actual_args: &mut [Type], expected_args: &[Type]) {
    for (actual, expected) in actual_args.iter_mut().zip(expected_args) {
        if *actual == Type::Unknown {
            *actual = expected.clone();
        }
    }
}
