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
) -> Option<EffectCallContext> {
    let constructor = resolve_effect_constructor(callee, expected, context)?;
    if args.len() != constructor.variant.payload_fields.len() {
        return None;
    }
    let unknown_args = vec![Type::Unknown; constructor.descriptor.type_parameters.len()];
    let expected_args = crate::adt::unification::adt_args(expected, constructor.descriptor)
        .unwrap_or(&unknown_args);
    if expected_args.is_empty() {
        let params = constructor_params(constructor, expected_args)?;
        let row = effect_row_in_type(expected);
        return check_declared_argument_list(&params, args, row.as_deref(), context);
    }
    let refused_divisor = std::cell::Cell::new(false);
    let query = ExprEffectContext {
        divisor_refusal: Some(&refused_divisor),
        ..context.clone()
    };
    let admitted = admitted_constructor(constructor, args, expected, expected_args, &query);
    notify_divisor_refusal(context, refused_divisor.get());
    match admitted {
        Some((_, call)) => Some(call),
        None if refused_divisor.get() => {
            refused_constructor_context(constructor, args, expected, expected_args, context)
        }
        None => None,
    }
}

// A failed payload cannot donate evidence for a constructor parameter. Its
// written carrier context and concrete payload declarations remain.
fn refused_constructor_context(
    constructor: crate::adt::descriptors::AdtConstructor<'_>,
    args: EffectCallArguments<'_>,
    expected: &Type,
    expected_args: &[Type],
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    let params = constructor_params(constructor, expected_args)?;
    let row = effect_row_in_type(expected);
    Some(
        check_declared_argument_list(&params, args, row.as_deref(), context)
            .filter(EffectCallContext::refuses_divisor)
            .unwrap_or_else(|| {
                EffectCallContext::refused_with_params(
                    &params,
                    None,
                    row.as_deref(),
                    args.len(),
                    None,
                    Vec::new(),
                )
            }),
    )
}

// A nested type query only needs an admitted constructor result. Check
// payloads before preparing captures, so a refused subtree does not trigger a
// new capture scan at every enclosing constructor.
pub(super) fn type_for_effect_constructor(
    callee: &Expr,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let constructor = resolve_effect_constructor(callee, expected, context)?;
    if args.len() != constructor.variant.payload_fields.len() {
        return None;
    }
    let unknown_args = vec![Type::Unknown; constructor.descriptor.type_parameters.len()];
    let expected_args = crate::adt::unification::adt_args(expected, constructor.descriptor)
        .unwrap_or(&unknown_args);
    admitted_constructor(constructor, args, expected, expected_args, context).map(|(ty, _)| ty)
}

fn constructor_params(
    constructor: crate::adt::descriptors::AdtConstructor<'_>,
    actual_args: &[Type],
) -> Option<Vec<Type>> {
    (0..constructor.variant.payload_fields.len())
        .map(|index| {
            crate::adt::type_operations::payload_type_with_resolved_args(
                constructor,
                index,
                |index| actual_args[index].clone(),
            )
        })
        .collect()
}

fn admitted_constructor(
    constructor: crate::adt::descriptors::AdtConstructor<'_>,
    args: EffectCallArguments<'_>,
    expected: &Type,
    expected_args: &[Type],
    context: &ExprEffectContext<'_>,
) -> Option<(Type, EffectCallContext)> {
    let EffectConstructorPayloads {
        mut actual_args,
        comparisons: payload_comparisons,
    } = effect_constructor_payloads(constructor, args, expected_args, context)?;
    let row_substitutions =
        checked_constructor_payload_rows(&payload_comparisons, expected, context)?;
    complete_constructor_type_args(&mut actual_args, expected_args);
    let result =
        crate::adt::type_operations::refined_constructed_type_from_args(constructor, &actual_args);
    let params = constructor_params(constructor, &actual_args)?
        .into_iter()
        .map(|ty| instantiate_effect_rows_in_type(&ty, &row_substitutions))
        .collect::<Vec<_>>();
    let bindings = complete_constructor_bindings(args, &params, context)?;
    Some((
        result,
        EffectCallContext::admitted(params.into(), bindings, &row_substitutions),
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
            callable_argument_comparisons(params, None, None, &arguments, Some(bindings), context)
                .types?;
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
) -> Option<crate::types::admission::Admission> {
    let call_bound_row = effect_row_in_type(expected);
    let row_substitutions = solve_call_bound_effect_row(
        call_bound_row.as_deref(),
        payload_comparisons
            .iter()
            .map(|(expected, actual)| (expected, actual)),
    );
    crate::types::admission::admit(
        true,
        true,
        payload_comparisons
            .iter()
            .map(|(expected, actual)| (expected, actual)),
        &row_substitutions,
        context.adts,
    )
}

fn complete_constructor_type_args(actual_args: &mut [Type], expected_args: &[Type]) {
    for (actual, expected) in actual_args.iter_mut().zip(expected_args) {
        if *actual == Type::Unknown {
            *actual = expected.clone();
        }
    }
}
