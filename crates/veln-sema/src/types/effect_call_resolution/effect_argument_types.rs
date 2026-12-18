mod row_admission;

pub(super) use row_admission::{
    callable_argument_comparisons, checked_callable_row_substitutions,
    effect_call_argument_comparisons,
};

use super::*;
use crate::adt::registry::AdtRegistry;
use crate::effect_rows::instantiate_effect_rows_in_type;

pub(super) fn type_for_effect_call_argument(
    expr: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let argument = effect_call_argument_evidence(expr, expected, context)?;
    argument.accepted.then_some(argument.ty)
}

// Keep recovery shapes available to inference without making acceptance depend
// on whether a caller supplied an optional notification cell. Every query
// captures acceptance; known consumers require it, while inference may use the
// shape only as constraint evidence.
fn effect_call_argument_evidence(
    expr: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<crate::call_resolution::generic::InstanceArgument> {
    let incomplete = std::cell::Cell::new(false);
    let mut context = context.clone();
    context.incomplete_argument = Some(&incomplete);
    let ty = query_effect_call_argument(expr, expected, &context)?;
    let ty = contextual_effect_argument_type(expr, expected, ty, &context);
    let accepted = !incomplete.get() && ty != Type::Unknown;
    Some(crate::call_resolution::generic::InstanceArgument { ty, accepted })
}

#[inline(never)]
fn contextual_effect_argument_type(
    expr: &Expr,
    expected: &Type,
    ty: Type,
    context: &ExprEffectContext<'_>,
) -> Type {
    if let Some(arguments) = context.argument_types.get() {
        arguments.observe_effect_argument(
            expr,
            Some(expected),
            &ty,
            context.current_module,
            context.current_package,
        );
    }
    context
        .explicit_calls
        .cyclic_effect_argument(
            expr,
            Some(expected),
            &ty,
            context.current_module,
            context.current_package,
            |actual| {
                !crate::type_relations::is_assignable_with_registry(expected, actual, context.adts)
            },
        )
        .cloned()
        .unwrap_or(ty)
}

fn query_effect_call_argument(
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
            expr,
            callee,
            EffectCallArguments::positional(args),
            expected,
            context,
        ),
        ExprKind::Binary {
            op: veln_ast::BinaryOp::PipeGreater,
            left,
            right,
        } => type_for_effect_pipeline(expr, left, right, expected, context),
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
        && context.explicit_calls.supports_scheme(function)
    {
        if !context.explicit_calls.supports_inference(function) {
            return None;
        }
        // A known scheme either selects here or awaits a complete
        // context. Private inference cannot add independent evidence;
        // do not copy visible bindings just to repeat that selection.
        let evidence = crate::call_resolution::generic::function_value_evidence(
            function,
            Some(expected),
            context.adts,
            |arguments| {
                context.explicit_calls.recursive_arguments_accepted(
                    context.bindings.caller(),
                    function,
                    arguments,
                )
            },
        )?;
        if !evidence.selected
            && let Some(incomplete) = context.incomplete_argument
        {
            incomplete.set(true);
        }
        return Some(evidence.ty);
    }
    let rejected_local = expr
        .callee_name_path()
        .and_then(|path| effect_callee_binding(path, context))
        .is_some_and(effect_binding_is_rejected);
    // Recovery-shaped locals must pass the shared value-admission query. A
    // Type-only shortcut would forget the initializer's negative provenance.
    (!rejected_local)
        .then(|| function_type_for_expr(expr, context))
        .flatten()
        .filter(|ty| {
            (!ty.contains_unknown() || expected.contains_unknown())
                && empty_record_dictionary_context(ty, Some(expected)).is_none()
        })
        .or_else(|| query_checked_effect_argument(expr, expected, context))
}

fn query_checked_effect_argument(
    expr: &Expr,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let (argument, refused_divisor) = infer_checked_effect_argument_type(
        expr,
        expected,
        context.current_module,
        context.current_package,
        context.uses,
        context.bindings,
        context.argument_types.get_or_init(|| {
            CheckedEffectArgumentTypes::new(
                context
                    .functions
                    .iter()
                    .map(crate::types::FunctionPublication::from),
                context.explicit_calls,
            )
        }),
        context.adts,
        context.retry_generic_arguments,
        EffectArgumentDeclarations {
            in_defer: context.in_defer,
            value_environment: context.value_environment,
            functions: EffectFunctionResolver::new(context),
            effects: context.user_effects,
            handlers: context.handlers,
            companion_access_targets: context.companion_effect_access_targets,
        },
    );
    notify_divisor_refusal(context, refused_divisor);
    argument.map(|argument| {
        if !argument.accepted
            && let Some(incomplete) = context.incomplete_argument
        {
            incomplete.set(true);
        }
        argument.ty
    })
}

pub(super) fn notify_divisor_refusal(context: &ExprEffectContext<'_>, refused: bool) {
    if refused && let Some(refusal) = context.divisor_refusal {
        refusal.set(true);
    }
}

fn type_for_effect_perform(
    effect: &[String],
    operation: &str,
    args: &[Expr],
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let signature = effect_operation_for_path(effect, operation, context)?;
    let call = check_declared_argument_list(
        &signature.params,
        EffectCallArguments::positional(args),
        None,
        context,
    )?;
    call.is_admitted().then_some(())?;
    Some(signature.return_type.clone())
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
    if !record_fields_are_unique(fields) {
        return None;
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
    expr: &Expr,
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
        expr,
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
    expr: &Expr,
    callee: &Expr,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    let path = callee.callee_name_path();
    let binding = path.and_then(|path| effect_callee_binding(path, context));
    // Test the selected value before extracting its callable shape. A local
    // can have written parameter and result types even if its initializer was
    // refused; neither invocation nor an enclosing handler is then admitted.
    if let Some(binding) = binding.filter(|binding| effect_binding_is_rejected(binding)) {
        notify_divisor_refusal(
            context,
            binding.argument_refusal() == crate::semantic_model::ValueRefusal::ZeroDivisor,
        );
        return None;
    }
    let target = effect_value_type_for_expr(callee, context);
    if matches!(callee.kind, ExprKind::TypeApply { .. }) {
        if let Some(instance) = explicit_effect_instance(callee, context) {
            return type_for_explicit_effect_call(&instance, args, context);
        }
        // Failed application of a named scheme must not become a monomorphic
        // call. Compiler-known typed calls and constructors are separate.
        if binding.is_some()
            || matches!(target, Some(EffectValueType::Function(signature))
                if context.explicit_calls.supports_scheme(signature))
        {
            return None;
        }
    }
    if target.is_none() && path.is_some_and(crate::effects::is_concurrency_call) {
        // Use the same checked query for inferred and written type arguments.
        // A compiler-known name alone supplies neither an admitted result
        // nor a valid construction argument.
        return query_checked_effect_argument(expr, expected, context);
    }

    type_for_resolved_effect_call(callee, target, args, expected, context)
}

fn type_for_resolved_effect_call(
    callee: &Expr,
    target: Option<EffectValueType<'_>>,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    if let Some(EffectValueType::Function(signature)) = target {
        if signature.refused_divisor_return {
            notify_divisor_refusal(context, true);
            return None;
        }
        if matches!(callee.kind, ExprKind::NamePath { .. })
            && crate::call_resolution::is_io_provider_function(signature)
        {
            match signature.name.as_str() {
                "state" => return type_for_effect_io_provider_allocation(args, expected, context),
                "update" => return type_for_effect_io_provider_update(args, expected, context),
                _ => {}
            }
        }
        if !signature.type_parameters.is_empty() {
            if !context.explicit_calls.supports_inference(signature)
                || args.len() != signature.params.len()
            {
                return None;
            }
            return type_for_inferred_effect_call(signature, args, expected, context);
        }
    }

    if let Some(constructed) =
        super::constructor_context::type_for_effect_constructor(callee, args, expected, context)
    {
        return Some(constructed);
    }
    type_for_callable_effect_call(target?.callable()?, args, context)
}

// The standard allocator is specialized by its initial value. The declaration
// placeholder `State<T>` is not the type of an admitted handler argument.
fn type_for_effect_io_provider_allocation(
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    use crate::call_resolution::io_provider_allocation_signature;
    use crate::type_relations::is_assignable_with_registry;

    if args.len() != 1 {
        return None;
    }
    let (initial_params, _) = io_provider_allocation_signature(Some(expected), None);
    let actual = type_for_effect_call_argument(args.iter().next()?, &initial_params[0], context)?;
    let (params, state) = io_provider_allocation_signature(Some(expected), Some(&actual));
    is_assignable_with_registry(&params[0], &actual, context.adts).then_some(state)
}

// The update result comes from the callback, not the declaration's `R` or
// the surrounding handler's expected type. Check all three actuals against
// the same specialized signature used when checking the body.
fn type_for_effect_io_provider_update(
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    use crate::call_resolution::{CallArgumentEvidence, io_provider_update_signature};

    if args.len() != 3 {
        return None;
    }
    let mut args = args.iter();
    let mut operand = || type_for_effect_call_argument(args.next()?, &Type::Unknown, context);
    let cell = operand()?;
    let value = operand()?;
    let step = operand()?;
    let (params, result) = io_provider_update_signature(
        Some(expected),
        CallArgumentEvidence {
            first: Some(&cell),
            second: Some(&value),
            third: Some(&step),
        },
    );
    let comparisons: Vec<_> = params.iter().zip([cell, value, step]).collect();
    checked_callable_row_substitutions(None, &comparisons, context.adts)?;
    Some(result)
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
    let substitutions = checked_callable_row_substitutions(
        call_bound_effect_row.as_deref(),
        &comparisons,
        context.adts,
    )?;
    Some(instantiate_effect_rows_in_type(return_type, &substitutions))
}

pub(super) fn inferred_ordinary_call_effects(
    signature: &FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> Option<(Vec<String>, EffectCallContext)> {
    let check = infer_effect_call_instance(signature, args, expected, context);
    if let Some(progress) = check.progress
        && let Some(admission) = progress.argument_admission()
    {
        return Some((
            signature.effects.clone(),
            EffectCallContext::admitted(
                progress.instance.params.clone(),
                check.bindings,
                admission,
            ),
        ));
    }
    check.recovery.map(|(params, completions)| {
        (
            Vec::new(),
            EffectCallContext::refused(params, check.bindings, completions),
        )
    })
}

struct EffectInstanceCheck {
    progress: Option<crate::call_resolution::generic::InstanceProgress>,
    bindings: Option<PrivateBindings>,
    recovery: Option<(crate::semantic_model::TypeArgs, ScopedArgumentCompletions)>,
}

fn infer_effect_call_instance(
    signature: &FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: Option<&Type>,
    context: &ExprEffectContext<'_>,
) -> EffectInstanceCheck {
    let arguments = args.iter().collect::<Vec<_>>();
    if let Some(mut bindings) = incomplete_effect_call_bindings(&arguments, context.bindings) {
        let (progress, recovery, refused_divisor) = infer_checked_effect_call_instance(
            signature,
            &arguments,
            expected,
            context.current_module,
            context.current_package,
            context.uses,
            &mut bindings,
            context.argument_types.get_or_init(|| {
                CheckedEffectArgumentTypes::new(
                    context
                        .functions
                        .iter()
                        .map(crate::types::FunctionPublication::from),
                    context.explicit_calls,
                )
            }),
            context.adts,
            context.retry_generic_arguments,
            EffectArgumentDeclarations {
                in_defer: context.in_defer,
                value_environment: context.value_environment,
                functions: crate::types::effect_call_resolution::EffectFunctionResolver::new(
                    context,
                ),
                effects: context.user_effects,
                handlers: context.handlers,
                companion_access_targets: context.companion_effect_access_targets,
            },
        );
        notify_divisor_refusal(context, refused_divisor);
        return EffectInstanceCheck {
            progress,
            bindings: Some(bindings),
            recovery,
        };
    }
    let mut rejected = vec![false; arguments.len()];
    let refused_divisor = std::cell::Cell::new(false);
    // Use the same bounded sibling completion and context-change retries as
    // type inference. In particular an aggregate of scheme references is
    // pending evidence, not an aggregate of rigid declaration types.
    let mut progress = crate::call_resolution::generic::infer_instance_with_evidence(
        signature,
        expected,
        context.adts,
        context.retry_generic_arguments,
        |index, param, retry| {
            let mut context = context.clone();
            context.retry_generic_arguments = retry;
            context.divisor_refusal = Some(&refused_divisor);
            let actual = effect_call_argument_evidence(arguments[index], param, &context);
            rejected[index] = actual.is_none() && !param.contains_unknown();
            actual
        },
    );
    notify_divisor_refusal(context, refused_divisor.get());
    if let Some(progress) = &mut progress {
        context.explicit_calls.restrict_recursive_progress(
            context.bindings.caller(),
            signature,
            progress,
        );
    }
    let recovery = if refused_divisor.get() {
        progress
            .as_ref()
            .map(|progress| (progress.instance.params.clone(), Vec::new()))
    } else {
        None
    };
    // Result-only holes can still complete later, without changing concrete
    // invocation effects. A failed query under a complete argument context,
    // however, is rejection rather than evidence for a pending result.
    EffectInstanceCheck {
        progress: progress.filter(|_| !rejected.iter().any(|rejected| *rejected)),
        bindings: None,
        recovery,
    }
}

fn type_for_inferred_effect_call(
    signature: &crate::types::signatures::FunctionSignature,
    args: EffectCallArguments<'_>,
    expected: &Type,
    context: &ExprEffectContext<'_>,
) -> Option<Type> {
    infer_effect_call_instance(signature, args, Some(expected), context)
        .progress
        .map(|progress| {
            if !progress.arguments_accepted()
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
    if !instance.recursive_instance_accepted
        && let Some(incomplete) = context.incomplete_argument
    {
        incomplete.set(true);
    }
    if args.len() != instance.params.len() {
        return None;
    }
    let comparisons = effect_call_argument_comparisons(
        args.iter(),
        &instance.params,
        None,
        instance.call_bound_row.as_deref(),
        context,
    )?;
    let substitutions = checked_callable_row_substitutions(
        instance.call_bound_row.as_deref(),
        &comparisons,
        context.adts,
    )?;
    Some(instantiate_effect_rows_in_type(
        &instance.result,
        &substitutions,
    ))
}

// Operations and handler construction have declared monomorphic parameters.
// Admit every argument before exporting contextual selection or completed locals.
// A perform additionally supplies its declared result type to its caller.
pub(super) fn checked_declared_arguments(
    params: &[Type],
    args: &[Expr],
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    check_declared_argument_list(params, EffectCallArguments::positional(args), None, context)
        .filter(EffectCallContext::is_admitted)
}

pub(super) fn check_declared_argument_list(
    params: &[Type],
    args: EffectCallArguments<'_>,
    row: Option<&str>,
    context: &ExprEffectContext<'_>,
) -> Option<EffectCallContext> {
    if params.len() != args.len() {
        return None;
    }
    let arguments = args.iter().collect::<Vec<_>>();
    let mut bindings = incomplete_effect_call_bindings(&arguments, context.bindings);
    let checked =
        callable_argument_comparisons(params, None, row, &arguments, bindings.as_mut(), context);
    notify_divisor_refusal(context, checked.refused_divisor);
    if checked.refused_divisor {
        return Some(super::callable_effects::refused_argument_context(
            params,
            None,
            row,
            args.len(),
            bindings,
            checked.completions,
        ));
    }
    let comparisons = checked.types?;
    let admission = checked_callable_row_substitutions(row, &comparisons, context.adts)?;
    let params = comparisons
        .iter()
        .map(|(param, _)| instantiate_effect_rows_in_type(param, &admission))
        .collect();
    Some(EffectCallContext::admitted(params, bindings, &admission))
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
