use super::*;
use crate::effect_rows::{
    effect_row_in_type, instantiate_effect_rows_in_type, solve_call_bound_effect_row,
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
        _ => contextual_function_type(expr, expected, context).or_else(|| {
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
            )
        }),
    }
}

fn contextual_function_type(
    expr: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    if let Some(function) = contextual_generic_function(expr, expected, context) {
        return crate::call_resolution::generic::function_value_instance(
            function,
            expected,
            context.adts,
        )
        .ok()
        .map(|(_, instance)| instance.ty);
    }
    function_type_for_expr(expr, context)
}

fn contextual_generic_function<'a>(
    expr: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'a>,
) -> Option<&'a FunctionSignature> {
    if crate::call_resolution::generic::complete_function_context(expected)
        && let Some(EffectValueType::Function(function)) = effect_value_type_for_expr(expr, context)
        && context.explicit_calls.supports_inference(function)
    {
        Some(function)
    } else {
        None
    }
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

fn type_for_effect_record(
    fields: &[veln_ast::RecordField],
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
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
    let comparisons = effect_call_argument_comparisons(args, params, variadic, context)?;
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
    context: &ExprEffectContext<'_>,
) -> Option<Vec<String>> {
    use crate::aggregate_type_join::GenericTypeConstraints;
    let (templates, _) = crate::call_resolution::generic::constraint_templates(signature);
    let (shapes, _) = crate::call_resolution::generic::instantiate(
        signature,
        &vec![Type::Unknown; signature.type_parameters.len()],
    );
    let mut constraints = GenericTypeConstraints::new(signature.type_parameters.len());
    let mut deferred_values = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        // A known scheme is not independent rigid-type evidence. Select it
        // only once sibling arguments provide a complete monotype context.
        let function = match effect_value_type_for_expr(arg, context) {
            Some(EffectValueType::Function(function))
                if context.explicit_calls.supports_inference(function) =>
            {
                Some(function)
            }
            _ => None,
        };
        if let Some(function) = function
            && !crate::call_resolution::generic::complete_function_context(&shapes[index])
        {
            deferred_values.push((index, function));
            continue;
        }
        let actual = if let Some(function) = function {
            Some(
                crate::call_resolution::generic::function_value_instance(
                    function,
                    &shapes[index],
                    context.adts,
                )
                .ok()?
                .1
                .ty,
            )
        } else {
            type_for_effect_call_argument(arg, &shapes[index], context)
        };
        if let Some(actual) = actual {
            if !crate::type_relations::is_assignable_with_registry(
                &shapes[index],
                &actual,
                context.adts,
            ) {
                return None;
            }
            constraints.contribute(&templates[index], &actual, Some(index), context.adts);
        }
    }
    validate_deferred_effect_call_values(signature, &constraints, &deferred_values, context)?;
    Some(signature.effects.clone())
}

fn validate_deferred_effect_call_values(
    signature: &FunctionSignature,
    constraints: &crate::aggregate_type_join::GenericTypeConstraints,
    deferred_values: &[(usize, &FunctionSignature)],
    context: &ExprEffectContext<'_>,
) -> Option<()> {
    // Result-only unknowns may remain pending. Concrete invocation effects
    // need no result substitution, but every callback selection must succeed.
    let solution = constraints.solve(context.adts).ok()?;
    if !deferred_values.is_empty() {
        let (params, _) = crate::call_resolution::generic::instantiate(signature, &solution);
        for &(index, function) in deferred_values {
            match crate::call_resolution::generic::function_value_instance(
                function,
                &params[index],
                context.adts,
            ) {
                Ok(_) => {}
                // The enclosing result context can still complete this shape.
                // As with result-only pending binders, it does not change the
                // callee's concrete effects. This is not a published selection.
                Err(crate::call_resolution::generic::FunctionValueFailure::Ambiguous)
                    if !crate::call_resolution::generic::complete_function_context(
                        &params[index],
                    ) => {}
                Err(_) => return None,
            }
        }
    }

    Some(())
}

fn type_for_inferred_effect_call(
    signature: &crate::types::signatures::FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let arguments = args.iter().collect::<Vec<_>>();
    crate::call_resolution::generic::infer_instance(
        signature,
        Some(expected),
        context.adts,
        context.retry_generic_arguments,
        |index, param, retry| {
            let mut context = context.clone();
            context.retry_generic_arguments = retry;
            type_for_effect_call_argument(arguments[index], param, &context)
        },
    )
    .map(|progress| {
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
    let comparisons = effect_call_argument_comparisons(args, &instance.params, None, context)?;
    comparisons
        .iter()
        .all(|(expected, actual)| {
            crate::type_relations::is_assignable_with_registry(expected, actual, context.adts)
        })
        .then(|| instance.result.clone())
}

fn effect_call_argument_comparisons<'a>(
    args: EffectCallArguments<'_>,
    params: &'a [Type],
    variadic: Option<&'a Type>,
    context: &ExprEffectContext<'_>,
) -> Option<Vec<(&'a Type, Type)>> {
    args.iter()
        .enumerate()
        .map(|(index, arg)| {
            let expected = params.get(index).or(variadic)?;
            Some((
                expected,
                type_for_effect_call_argument(arg, expected, context)?,
            ))
        })
        .collect()
}

fn type_for_effect_schema_call(
    schema: &[String],
    helper_name_for: fn(&str) -> String,
    args: &[&Expr],
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let (schema_name, qualifier) = schema.split_last()?;
    let mut helper_path = qualifier.to_vec();
    helper_path.push(helper_name_for(schema_name));
    let signature =
        effect_function_signature_path(&helper_path, context, context.companion_access_targets)?;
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
