use super::*;
use crate::effect_rows::{
    effect_row_in_type, instantiate_effect_rows_in_type, mask_call_bound_effect_row,
    solve_call_bound_effect_row,
};
use crate::types::effect_inference::user_effect_signature_for_path;

pub(super) fn type_for_effect_call_argument(
    expr: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    match &expr.kind {
        ExprKind::SchemaDecode {
            schema,
            input,
            base,
        } => type_for_effect_schema_call(
            schema,
            schema_decode_step_function_name,
            &[input, base],
            context,
        ),
        ExprKind::SchemaEncode { schema, value } => {
            type_for_effect_schema_call(schema, schema_encode_function_name, &[value], context)
        }
        ExprKind::SchemaValidate {
            schema,
            value,
            base,
            ..
        } => type_for_effect_schema_call(
            schema,
            schema_runtime_validation_function_name,
            &[value, base],
            context,
        ),
        ExprKind::StringLiteral(_) => Some(Type::string()),
        ExprKind::IntLiteral(_) => Some(Type::int()),
        ExprKind::FloatLiteral { .. } => Some(Type::float()),
        ExprKind::BoolLiteral(_) => Some(Type::bool()),
        ExprKind::Unit => Some(Type::unit()),
        ExprKind::Perform {
            effect,
            operation,
            args,
            ..
        } => type_for_effect_perform(effect, operation, args, context),
        ExprKind::Record(fields) => type_for_effect_record(fields, expected, context),
        ExprKind::List(items) => type_for_effect_list(items, expected, context),
        ExprKind::Call { callee, args } => type_for_effect_call(
            callee,
            EffectCallArguments::positional(args),
            expected,
            context,
        ),
        ExprKind::Binary {
            op: veln_ast::BinaryOp::PipeGreater,
            left,
            right,
        } => type_for_effect_pipeline(left, right, expected, context),
        _ => type_for_contextual_effect_argument(expr, expected, context),
    }
}

// Keep scheme selection and private recovery acceptance at one boundary.
fn type_for_contextual_effect_argument(
    expr: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    if let Some(EffectValueType::Function(function)) = effect_value_type_for_expr(expr, context)
        && context.explicit_calls.supports_inference(function)
    {
        // A known scheme either selects here or awaits a complete
        // context. Private inference cannot add independent evidence;
        // do not copy visible bindings just to repeat that selection.
        return crate::call_resolution::generic::function_value_inference_type(
            function,
            Some(expected),
            context.adts,
        );
    }
    function_type_for_expr(expr, context)
        .filter(|ty| {
            (!ty.contains_unknown() || expected.contains_unknown())
                && empty_record_dictionary_context(ty, Some(expected)).is_none()
        })
        .or_else(|| {
            infer_checked_effect_argument_type(
                expr,
                expected,
                context.current_module,
                context.current_package,
                context.uses,
                context.bindings,
                context.argument_types.get_or_init(|| {
                    CheckedEffectArgumentTypes::new(context.functions, context.explicit_calls)
                }),
                context.adts,
                context.retry_generic_arguments,
                EffectArgumentDeclarations {
                    functions: crate::types::effect_call_resolution::EffectFunctionResolver::new(
                        context,
                    ),
                    effects: context.user_effects,
                    companion_access_targets: context.companion_effect_access_targets,
                },
            )
            .map(|argument| {
                if !argument.accepted
                    && let Some(incomplete) = context.incomplete_argument
                {
                    incomplete.set(true);
                }
                argument.ty
            })
        })
}

fn type_for_effect_perform(
    effect: &[String],
    operation: &str,
    args: &[Expr],
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let effect = user_effect_signature_for_path(
        effect,
        context.uses,
        context.current_module,
        context.current_package,
        context.user_effects,
        context.companion_effect_access_targets,
    )?;
    let operation = effect
        .operations
        .iter()
        .find(|candidate| candidate.name == operation)?;
    if args.len() != operation.params.len() {
        return None;
    }
    for (arg, param) in args.iter().zip(&operation.params) {
        let actual = type_for_effect_call_argument(arg, param, context)?;
        if !crate::type_relations::is_assignable_with_registry(param, &actual, context.adts) {
            return None;
        }
    }
    Some(operation.return_type.clone())
}

// Keep element queries in this read-only context, just like record fields.
// Falling back to private body inference would copy every visible binding for
// every list argument and every contextual retry.
fn type_for_effect_list(
    items: &[Expr],
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let element = expected.vec_part().unwrap_or(&Type::Unknown);
    if !element.contains_unknown() {
        for item in items {
            let actual = type_for_effect_call_argument(item, element, context)?;
            if !crate::type_relations::is_assignable_with_registry(element, &actual, context.adts) {
                return None;
            }
        }
        return Some(Type::vec(element.clone()));
    }
    let mut result = Type::Unknown;
    let mut joined: Option<crate::aggregate_type_join::AggregateTypeJoin> = None;
    for item in items {
        let actual = type_for_effect_call_argument(item, element, context)?;
        if let Some(joined) = joined.as_mut() {
            if !joined.try_join(context.adts, &actual) {
                return None;
            }
        } else if result == Type::Unknown {
            // Unknown is not a join domain. Scalars use exact equality;
            // records and ADTs initialize a structural join from real evidence.
            joined = crate::aggregate_type_join::AggregateTypeJoin::new(context.adts, &actual);
            result = actual;
        } else if actual != result && actual != Type::Unknown {
            return None;
        }
    }
    match joined {
        Some(joined) => joined.resolved_result_type().map(Type::vec),
        None => Some(Type::vec(result)),
    }
}

fn type_for_effect_record(
    fields: &[veln_ast::RecordField],
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    if fields.is_empty()
        && let Some(dictionary) =
            empty_record_dictionary_context(&Type::Record(Vec::new()), Some(expected))
    {
        return Some(dictionary.clone());
    }
    let expected_fields = match expected {
        Type::Record(fields) => fields.as_slice(),
        Type::Unknown => &[],
        _ => return None,
    };
    fields
        .iter()
        .map(|field| {
            let expected_field = expected_fields
                .iter()
                .find(|(name, _)| name == &field.name)
                .map_or(&Type::Unknown, |(_, ty)| ty);
            Some((
                field.name.clone(),
                type_for_effect_call_argument(&field.expr, expected_field, context)?,
            ))
        })
        .collect::<Option<Vec<_>>>()
        .map(Type::Record)
}

fn type_for_effect_pipeline(
    left: &Expr,
    right: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let ExprKind::Call { callee, args } = &right.kind else {
        return None;
    };
    if !matches!(callee.kind, ExprKind::NamePath { .. }) {
        return None;
    }
    type_for_effect_call(
        callee,
        EffectCallArguments {
            piped: Some(left),
            positional: args,
        },
        expected,
        context,
    )
}

fn type_for_effect_call(
    callee: &Expr,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    if matches!(callee.kind, ExprKind::TypeApply { .. }) {
        if let Some(instance) = explicit_effect_instance(callee, context) {
            return type_for_explicit_effect_call(&instance, args, context);
        }
        if matches!(callee.callee_name_path(), Some([name]) if context.bindings.iter().any(|binding| binding.name == *name))
        {
            return None;
        }
    }

    if let Some(EffectValueType::Function(signature)) = effect_value_type_for_expr(callee, context)
        && context.explicit_calls.supports_inference(signature)
        && args.len() == signature.params.len()
    {
        return type_for_inferred_effect_call(signature, args, expected, context);
    }

    if let Some(constructed) = type_for_effect_constructor_call(callee, args, expected, context) {
        return Some(constructed);
    }
    type_for_callable_effect_call(
        effect_value_type_for_expr(callee, context)?.callable()?,
        args,
        context,
    )
}

fn type_for_callable_effect_call(
    callable: EffectCallableType<'_>,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let EffectCallableType {
        params,
        variadic,
        return_type,
        call_bound_effect_row,
    } = callable;
    let arity_matches =
        args.len() >= params.len() && (variadic.is_some() || args.len() == params.len());
    if !arity_matches {
        return None;
    }
    let comparisons = effect_call_argument_comparisons(
        args.iter(),
        params,
        variadic,
        call_bound_effect_row.as_deref(),
        context,
    )?;
    let substitutions = solve_call_bound_effect_row(
        call_bound_effect_row.as_deref(),
        comparisons
            .iter()
            .map(|(expected, actual)| (*expected, actual)),
    );
    if comparisons.iter().any(|(expected, actual)| {
        !crate::type_relations::is_assignable_with_registry(
            &instantiate_effect_rows_in_type(expected, &substitutions),
            actual,
            context.adts,
        )
    }) {
        return None;
    }
    Some(instantiate_effect_rows_in_type(return_type, &substitutions))
}

pub(super) fn inferred_ordinary_call_effects(
    signature: &FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> Option<(Vec<String>, EffectCallContext)> {
    let (progress, bindings) = infer_effect_call_instance(signature, args, expected, context)?;
    // A callable shape is constraint evidence, not a selected callback. Only
    // accepted arguments can retain effects while a result completes later.
    (progress.complete || progress.result_only_pending).then(|| {
        (
            signature.effects.clone(),
            EffectCallContext {
                params: progress.instance.params,
                bindings,
            },
        )
    })
}

fn infer_effect_call_instance(
    signature: &FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> Option<(
    crate::call_resolution::generic::InstanceProgress,
    Option<PrivateBindings>,
)> {
    let arguments = args.iter().collect::<Vec<_>>();
    if let Some(mut bindings) = incomplete_effect_call_bindings(&arguments, context.bindings) {
        let progress = infer_checked_effect_call_instance(
            signature,
            &arguments,
            expected,
            context.current_module,
            context.current_package,
            context.uses,
            &mut bindings,
            context.argument_types.get_or_init(|| {
                CheckedEffectArgumentTypes::new(context.functions, context.explicit_calls)
            }),
            context.adts,
            context.retry_generic_arguments,
            EffectArgumentDeclarations {
                functions: crate::types::effect_call_resolution::EffectFunctionResolver::new(
                    context,
                ),
                effects: context.user_effects,
                companion_access_targets: context.companion_effect_access_targets,
            },
        )?;
        return Some((progress, Some(bindings)));
    }
    let mut rejected = vec![false; arguments.len()];
    // Use the same bounded sibling completion and context-change retries as
    // type inference. In particular an aggregate of scheme references is
    // pending evidence, not an aggregate of rigid declaration types.
    let progress = crate::call_resolution::generic::infer_instance_with_evidence(
        signature,
        expected,
        context.adts,
        context.retry_generic_arguments,
        |index, param, retry| {
            let incomplete = std::cell::Cell::new(false);
            let mut context = context.clone();
            context.retry_generic_arguments = retry;
            context.incomplete_argument = Some(&incomplete);
            let actual = type_for_effect_call_argument(arguments[index], param, &context);
            rejected[index] = actual.is_none() && !param.contains_unknown();
            actual.map(|ty| crate::call_resolution::generic::InstanceArgument {
                ty,
                accepted: !incomplete.get(),
            })
        },
    )?;
    // Result-only holes can still complete later, without changing concrete
    // invocation effects. A failed query under a complete argument context,
    // however, is rejection rather than evidence for a pending result.
    (!rejected.iter().any(|rejected| *rejected)).then_some((progress, None))
}

fn type_for_inferred_effect_call(
    signature: &crate::types::signatures::FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    infer_effect_call_instance(signature, args, Some(expected), context).map(|(progress, _)| {
        if !progress.complete
            && !progress.result_only_pending
            && let Some(incomplete) = context.incomplete_argument
        {
            incomplete.set(true);
        }
        if context.retry_generic_arguments {
            progress.into_result_type()
        } else {
            progress.instance.result
        }
    })
}

fn type_for_explicit_effect_call(
    instance: &crate::call_resolution::generic::ExplicitCallType,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    if args.len() != instance.params.len() {
        return None;
    }
    let comparisons =
        effect_call_argument_comparisons(args.iter(), &instance.params, None, None, context)?;
    comparisons
        .iter()
        .all(|(expected, actual)| {
            crate::type_relations::is_assignable_with_registry(expected, actual, context.adts)
        })
        .then(|| instance.result.clone())
}

pub(super) fn effect_call_argument_comparisons<'a, 'e>(
    args: impl Iterator<Item = &'e Expr>,
    params: &'a [Type],
    variadic: Option<&'a Type>,
    row: Option<&str>,
    context: &ExprEffectContext<'_>,
) -> Option<Vec<(&'a Type, Type)>> {
    args.enumerate()
        .map(|(index, arg)| {
            let expected = params.get(index).or(variadic)?;
            // The call-bound row is not evidence for an independent ordinary
            // instance inside this argument. Gather its actual type without
            // that row, then let the caller solve and check the original
            // parameter. Rigid enclosing rows remain in the expected type.
            let masked = row.map(|row| mask_call_bound_effect_row(expected, row));
            let actual =
                type_for_effect_call_argument(arg, masked.as_ref().unwrap_or(expected), context)?;
            Some((expected, actual))
        })
        .collect()
}

fn type_for_effect_schema_call(
    schema: &[String],
    helper_name_for: fn(&str) -> String,
    args: &[&Expr],
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let signature = EffectFunctionResolver::new(context).schema_helper(schema, helper_name_for)?;
    if args.len() != signature.params.len() {
        return None;
    }
    for (arg, param) in args.iter().zip(&signature.params) {
        let actual = type_for_effect_call_argument(arg, param, context)?;
        if !crate::type_relations::is_assignable_with_registry(param, &actual, context.adts) {
            return None;
        }
    }
    Some(signature.return_type.clone())
}

fn type_for_effect_constructor_call(
    callee: &Expr,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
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
    if matches!(segments, [name] if context.bindings.iter().any(|binding| binding.name == *name))
        || args.len() != constructor.variant.payload_fields.len()
    {
        return None;
    }
    let unknown_args = vec![Type::Unknown; constructor.descriptor.type_parameters.len()];
    let expected_args = crate::adt::unification::adt_args(expected, constructor.descriptor)
        .unwrap_or(&unknown_args);
    let EffectConstructorPayloads {
        mut actual_args,
        comparisons: payload_comparisons,
    } = effect_constructor_payloads(constructor, args, expected_args, context)?;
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
    complete_constructor_type_args(&mut actual_args, expected_args);
    Some(crate::adt::type_operations::refined_constructed_type_from_args(constructor, &actual_args))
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

fn complete_constructor_type_args(actual_args: &mut [Type], expected_args: &[Type]) {
    for (actual, expected) in actual_args.iter_mut().zip(expected_args) {
        if *actual == Type::Unknown {
            *actual = expected.clone();
        }
    }
}
