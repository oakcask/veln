use super::call_site_resolution::private_payload_constructor;
use super::*;
use crate::effect_rows::call_bound_effect_row;
pub(super) use row_calls::replay_private_row_comparisons;

mod constructor_calls;
use constructor_calls::infer_private_constructor_call;

mod ordinary_calls;
use ordinary_calls::infer_private_ordinary_call;
pub(super) use ordinary_calls::infer_private_ordinary_instance;

mod row_calls;
use row_calls::infer_private_row_call;

// Keep value provenance until the expression boundary. In particular an ADT's
// declared payload type can retain a refused callable even when it contributed
// nothing to its type-argument substitution.
pub(super) fn infer_private_signature_call_outcome(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    if let ExprKind::NamePath { segments, .. } = &callee.kind
        && !matches!(segments.as_slice(), [name] if context.bindings.visible_index(name).is_some())
        && let Some(constructor) = private_payload_constructor(
            segments,
            expected,
            context.current_module,
            context.uses,
            context.adts,
        )
    {
        context.bindings.record_defer_reference(callee);
        return infer_private_constructor_call(constructor, args, expected, context);
    }
    let lexical_binding = callee.callee_name_path().and_then(|path| {
        let [name] = path else { return None };
        Some(&context.bindings[context.bindings.visible_index(name)?])
    });
    let lexical_refusal = lexical_binding.map_or(ValueRefusal::None, |binding| {
        binding.private_recovery_only.refusal()
    });
    let instance_refusal =
        lexical_refusal | ValueRefusal::from(matches!(callee.kind, ExprKind::TypeApply { .. }));
    let rejected_selection = lexical_binding.and_then(|binding| {
        binding
            .private_selected_constraints
            .as_ref()
            .filter(|fact| fact.has_recovery())
            .cloned()
    });
    let mut outcome = infer_private_non_constructor_call(callee, args, expected, context);
    if !context.accepted {
        outcome = outcome.with_rejected_result(instance_refusal);
    }
    outcome.selected_constraints =
        rejected_selection.map(|fact| crate::semantic_model::ResultRecovery::whole(fact.refusal()));
    outcome
}

fn infer_private_non_constructor_call(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    context.bindings.record_defer_reference(callee);
    if matches!(callee.kind, ExprKind::TypeApply { .. }) {
        return infer_private_explicit_call(callee, args, context)
            .or_else(|| infer_private_compiler_known_call(callee, args, expected, context))
            .unwrap_or_else(|| {
                context.accepted = false;
                PrivateExprInference::successful(Type::Unknown)
            });
    }
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        // Unsupported callees (including method syntax) reject the invocation,
        // even when a surrounding block later has a concrete recovery tail.
        // Visit independent operands, but publish no speculative completion.
        context.bindings.begin_inference_transaction();
        context.infer_outcome(callee, None);
        for arg in args {
            context.infer_outcome(arg, None);
        }
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
        return PrivateExprInference::successful(Type::Unknown);
    };
    // A lexical value shadows every declaration/prelude, even when it is not
    // callable. Read the callable's result (which may itself be a function),
    // not the result of invoking a transported callback.
    if let [name] = segments.as_slice()
        && let Some(index) = context
            .bindings
            .iter()
            .rposition(|binding| binding.name == *name)
    {
        return infer_private_binding_call(index, args, expected, context);
    }
    if let Some(return_type) =
        infer_private_declared_signature_call(segments, args, expected, context)
    {
        return return_type;
    }
    if let Some(return_type) = private_declared_call_return(segments, context) {
        return PrivateExprInference::successful(return_type.clone());
    }
    infer_private_prelude_call(segments, args, expected, context).unwrap_or_else(|| {
        // A missing callee is not an incomplete lexical monotype. Retain an
        // unknown for recovery, but do not admit the containing argument.
        context.accepted = false;
        PrivateExprInference::successful(Type::Unknown)
    })
}

// Compiler-known typed calls are not scheme instances, but their concrete
// result is still needed to distinguish complete locals from unresolved ones.
fn infer_private_compiler_known_call(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    let segments = callee.callee_name_path()?;
    if matches!(segments, [name] if context.bindings.visible_index(name).is_some())
        || private_declared_call_signature(segments, context).is_some()
    {
        return None;
    }
    crate::effects::concurrency_origin(segments, callee)?;
    context.bindings.begin_inference_transaction();
    let handle = args.first().map(|arg| context.infer(arg, None));
    let Some(signature) = crate::call_resolution::type_applied_concurrency_signature(
        callee,
        expected,
        handle.as_ref(),
        |ty| context.canonicalize_annotation_type(ty),
    ) else {
        context.bindings.rollback_inference_transaction();
        return None;
    };
    // A concrete host-call recovery signature does not prove the written
    // type arguments resolved. Use the same owner-validated snapshot as
    // ordinary explicit calls, including caller-owned rigid binders.
    let annotations_accepted = context.signatures_by_path.is_some_and(|signatures| {
        signatures.explicit_calls.arguments.contains_key(
            &crate::types::call_query_facts::ExplicitCallSite::new(
                callee,
                context.current_module,
                context.current_package,
            ),
        )
    });
    let refusal = infer_private_monomorphic_arguments(&signature.params, None, args, context);
    if annotations_accepted && context.accepted {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
    }
    Some(PrivateExprInference::successful(signature.return_type).with_rejected_result(refusal))
}

// Keep lexical callable cloning out of the recursive declared-call frame.
fn infer_private_binding_call(
    index: usize,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let binding = &context.bindings[index];
    context.accepted &= !binding.private_recovery_only.has_recovery()
        && binding
            .private_selected_constraints
            .as_ref()
            .is_none_or(|fact| !fact.has_recovery());
    if let Some(scheme) = binding.generic_scheme.clone() {
        if !context
            .signatures_by_path
            .is_some_and(|signatures| signatures.explicit_calls.supports_inference(&scheme))
        {
            context.accepted = false;
            return PrivateExprInference::successful(Type::Unknown);
        }
        return infer_private_ordinary_call(&scheme, args, expected, context);
    }
    infer_private_lexical_call(
        binding.ty.clone(),
        binding.call_bound_effect_row.clone(),
        args,
        context,
    )
}

fn infer_private_lexical_call(
    callable: Type,
    declared_row: Option<String>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    if let Type::Function {
        params,
        variadic,
        return_type,
        effects,
    } = callable
    {
        let row = declared_row.or_else(|| {
            call_bound_effect_row(&params, variadic.as_deref(), &return_type, &effects)
        });
        if let Some(row) = row {
            return infer_private_row_call(
                &params,
                variadic.as_deref(),
                &return_type,
                &row,
                args,
                context,
            );
        }
        infer_private_fixed_call(&params, variadic.as_deref(), *return_type, args, context)
    } else {
        context.bindings.begin_inference_transaction();
        *context.failures += 1;
        let refusal = args.iter().fold(ValueRefusal::None, |refusal, arg| {
            refusal | context.infer_outcome(arg, None).argument_refusal()
        });
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
        // A provisional callee shape cannot make a required argument's
        // refused result disappear before the callback parameter is inferred.
        PrivateExprInference::successful(Type::Unknown).with_rejected_result(refusal)
    }
}

fn infer_private_declared_signature_call(
    segments: &[String],
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    let signature = private_declared_call_signature(segments, context)?.clone();
    if !signature.type_parameters.is_empty() {
        // Match omitted-call admission in the body checker and effect
        // collector. A recovery unknown is not an accepted invocation and
        // must not commit completion performed in a nested argument region.
        if !context
            .signatures_by_path?
            .explicit_calls
            .supports_inference(&signature)
        {
            context.accepted = false;
            return Some(PrivateExprInference::successful(Type::Unknown));
        }
        return Some(infer_private_ordinary_call(
            &signature, args, expected, context,
        ));
    }
    Some(infer_private_known_signature_call(signature, args, context))
}

fn infer_private_known_signature_call(
    signature: FunctionSignature,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let refusal = context.signatures_by_path.map_or_else(
        || {
            if signature.refused_divisor_return {
                ValueRefusal::ZeroDivisor
            } else {
                ValueRefusal::None
            }
        },
        |signatures| signatures.result_refusal(&signature),
    );
    if refusal != ValueRefusal::None {
        // Arguments are still checked independently, but a refused result
        // cannot complete locals or serve as evidence for an enclosing call.
        context.bindings.begin_inference_transaction();
        infer_private_monomorphic_arguments(
            &signature.params,
            signature.variadic.as_ref(),
            args,
            context,
        );
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
        return PrivateExprInference::rejected(signature.return_type).with_rejected_result(refusal);
    }
    // Ordinary type inference deliberately excludes joint type/row binders.
    if signature.type_parameters.is_empty()
        && let Some(row) = call_bound_effect_row(
            &signature.params,
            signature.variadic.as_ref(),
            &signature.return_type,
            &signature.effects,
        )
    {
        return infer_private_row_call(
            &signature.params,
            signature.variadic.as_ref(),
            &signature.return_type,
            &row,
            args,
            context,
        );
    }
    infer_private_fixed_call(
        &signature.params,
        signature.variadic.as_ref(),
        signature.return_type,
        args,
        context,
    )
}

fn infer_private_prelude_call(
    segments: &[String],
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    // Missing declarations may use compiler prelude signatures. An ambiguous
    // source name is instead a conclusive refusal, including in shape queries.
    if matches!(
        private_declared_call_lookup(segments, context),
        crate::types::signatures::FunctionLookup::Ambiguous
    ) {
        context.accepted = false;
        return Some(PrivateExprInference::successful(Type::Unknown));
    }
    if let Some(signature) = crate::prelude::source_less_scheme(segments, context.current_package) {
        return Some(infer_private_ordinary_call(
            signature, args, expected, context,
        ));
    }
    let (params, return_type) = match segments {
        [name] => crate::prelude::prelude_signature(name, expected)?,
        _ => {
            let (_, params, result) =
                crate::prelude::qualified_prelude_signature(segments, expected).or_else(|| {
                    crate::prelude::qualified_prelude_builtin_signature_with_input_in_package(
                        segments,
                        expected,
                        None,
                        context.current_package,
                    )
                })?;
            (params, result)
        }
    };
    Some(infer_private_fixed_call(
        &params,
        None,
        return_type,
        args,
        context,
    ))
}

fn private_declared_call_signature<'a>(
    segments: &[String],
    context: &'a PrivateSignatureInferContext<'_, '_>,
) -> Option<&'a FunctionSignature> {
    private_declared_call_lookup(segments, context).found()
}

fn private_declared_call_lookup<'a>(
    segments: &[String],
    context: &'a PrivateSignatureInferContext<'_, '_>,
) -> crate::types::signatures::FunctionLookup<'a> {
    if let Some(declarations) = context.effect_declarations {
        return declarations.functions.lookup(segments);
    }
    let Some(signatures) = context.signatures_by_path else {
        return crate::types::signatures::FunctionLookup::Missing;
    };
    call_site_resolution::private_call_site_function_lookup(
        segments,
        context.current_module,
        context.current_package,
        context.uses,
        signatures,
    )
}

fn private_declared_call_return<'a>(
    segments: &[String],
    context: &'a PrivateSignatureInferContext<'_, '_>,
) -> Option<&'a Type> {
    if context.effect_declarations.is_some() || context.signatures_by_path.is_some() {
        return private_declared_call_signature(segments, context)
            .map(|signature| &signature.return_type);
    }
    // Early private-slot discovery has only return shapes, not declarations.
    // Effect admission never uses this recovery-only map.
    match segments {
        [name] => context.returns_by_path.get(&(
            context.current_package.map(str::to_string),
            context.current_module.map(str::to_string),
            name.clone(),
        )),
        [_, .., name] => imported_use_for_path_in_owner(
            context.uses,
            &segments[..segments.len() - 1],
            context.current_module,
            context.current_package,
        )
        .and_then(|use_decl| {
            context.returns_by_path.get(&(
                use_decl.resolved_target().package,
                Some(use_decl.name.clone()),
                name.clone(),
            ))
        }),
        _ => None,
    }
}

fn infer_private_explicit_call(
    callee: &Expr,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    let Some(instance) = private_explicit_call_type(callee, context).map(|i| i.into_owned()) else {
        return infer_private_explicit_recovery(callee, args, context);
    };
    // A shape query still advances valid argument completion in its scratch
    // lexical state: this call may precede another use in a block. Keep the
    // fixed result separately so value/row rejection cannot erase its shape.
    let independent_result = context
        .numeric_shape_only
        .then(|| instance.result.as_type().clone());
    if !instance.recursive_instance_accepted {
        let refusal = infer_rejected_explicit_arguments(args, None, context);
        return Some(
            PrivateExprInference::successful(independent_result.unwrap_or(Type::Unknown))
                .with_rejected_result(refusal),
        );
    }
    let mut outcome = if let Some(row) = &instance.call_bound_row {
        infer_private_row_call(&instance.params, None, &instance.result, row, args, context)
    } else {
        let refusal = infer_private_monomorphic_arguments(&instance.params, None, args, context);
        PrivateExprInference::successful(instance.result.as_type().clone())
            .with_rejected_result(refusal)
    };
    if let Some(independent_result) = independent_result {
        outcome.ty = independent_result;
    }
    Some(outcome)
}

fn infer_private_explicit_recovery(
    callee: &Expr,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    let segments = callee.callee_name_path()?;
    let signature = if let [name] = segments
        && let Some(index) = context.bindings.visible_index(name)
    {
        context.bindings[index].generic_scheme.as_deref()?
    } else {
        private_declared_call_signature(segments, context)?
    };
    let explicit = &context.signatures_by_path?.explicit_calls;
    if !explicit.supports_scheme(signature) {
        return None;
    }
    let recovered = explicit
        .recovery_arguments(
            callee,
            signature,
            context.current_module,
            context.current_package,
            context.bindings.caller(),
        )
        .map(|arguments| {
            let (params, result) =
                crate::call_resolution::generic::instantiate(signature, arguments);
            let row = call_bound_effect_row(&params, None, &result, &signature.effects);
            let params = params
                .iter()
                .map(|param| {
                    row.as_deref().map_or_else(
                        || param.clone(),
                        |row| crate::effect_rows::mask_call_bound_effect_row(param, row),
                    )
                })
                .collect::<Vec<_>>();
            (params, result)
        });
    // Target, annotation and recursive rejection precede parameter checking.
    // Otherwise retain written parameter context, but never its completion.
    let refusal = infer_rejected_explicit_arguments(
        args,
        recovered.as_ref().map(|(params, _)| params.as_slice()),
        context,
    );
    Some(
        PrivateExprInference::successful(recovered.map_or(Type::Unknown, |(_, result)| result))
            .with_rejected_result(refusal),
    )
}

fn infer_rejected_explicit_arguments(
    args: &[Expr],
    params: Option<&[Type]>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> ValueRefusal {
    context.bindings.begin_inference_transaction();
    let mut refusal = ValueRefusal::None;
    for (index, arg) in args.iter().enumerate() {
        refusal |= context
            .infer_outcome(arg, params.and_then(|params| params.get(index)))
            .value_refusal();
    }
    context.bindings.rollback_inference_transaction();
    context.accepted = false;
    refusal
}

// Fixed results can supply numeric context without probing argument trees.
// This shares lexical shadowing and explicit-list resolution with real calls;
// it does not certify admission or select an omitted result binder.
pub(super) fn private_fixed_numeric_call_result(
    callee: &Expr,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    if matches!(callee.kind, ExprKind::TypeApply { .. }) {
        return private_explicit_call_type(callee, context)
            .and_then(|instance| private_fixed_numeric_type(&instance.result));
    }
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return None;
    };
    if let [name] = segments.as_slice()
        && let Some(index) = context.bindings.visible_index(name)
    {
        let binding = &context.bindings[index];
        if let Some(scheme) = &binding.generic_scheme {
            return context
                .signatures_by_path?
                .explicit_calls
                .supports_inference(scheme)
                .then(|| private_fixed_numeric_type(&scheme.return_type))
                .flatten();
        }
        return match &binding.ty {
            Type::Function { return_type, .. } => private_fixed_numeric_type(return_type),
            _ => None,
        };
    }
    if let Some(signature) = private_declared_call_signature(segments, context) {
        return (signature.type_parameters.is_empty()
            || context
                .signatures_by_path?
                .explicit_calls
                .supports_inference(signature))
        .then(|| private_fixed_numeric_type(&signature.return_type))
        .flatten();
    }
    private_declared_call_return(segments, context).and_then(private_fixed_numeric_type)
}

pub(super) fn private_fixed_numeric_type(ty: &Type) -> Option<Type> {
    (ty == &Type::float() || ty == &Type::int()).then(|| ty.clone())
}

fn private_explicit_call_type<'a>(
    callee: &Expr,
    context: &'a PrivateSignatureInferContext<'_, '_>,
) -> Option<std::borrow::Cow<'a, crate::call_resolution::generic::ExplicitCallType>> {
    let explicit = &context.signatures_by_path?.explicit_calls;
    let local = callee
        .callee_name_path()
        .and_then(|segments| match segments {
            [name] => context
                .bindings
                .iter()
                .rev()
                .find(|binding| binding.name == *name),
            _ => None,
        });
    if let Some(binding) = local {
        Some(std::borrow::Cow::Owned(explicit.scheme_instance(
            callee,
            binding.generic_scheme.as_deref()?,
            context.current_module,
            context.current_package,
            context.bindings.caller(),
        )?))
    } else {
        explicit
            .get(callee, context.current_module, context.current_package)
            .map(std::borrow::Cow::Borrowed)
    }
}

// A fixed result type is useful for diagnostics, but the value depends on
// its argument computations. Retain refusal separately from the result shape.
fn infer_private_fixed_call(
    params: &[Type],
    variadic: Option<&Type>,
    return_type: Type,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> PrivateExprInference {
    let rejected_argument_value =
        infer_private_monomorphic_arguments(params, variadic, args, context);
    PrivateExprInference::successful(return_type).with_rejected_result(rejected_argument_value)
}

// Argument admission owns the transaction independently of fixed-result shape
// discovery. A rejected argument must not complete a preceding scratch local.
fn infer_private_monomorphic_arguments(
    params: &[Type],
    variadic: Option<&Type>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> ValueRefusal {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let arity_matches = private_arity_matches(params, variadic, args);
    if !arity_matches {
        *context.failures += 1;
    }
    let arguments = check_fixed_private_arguments(params, variadic, None, args, context);
    let accepted = arity_matches && arguments.complete && *context.failures == failures;
    // A refusal already diagnosed by name/type-application validation may not
    // increment this query's failure counter. It still rejects the whole call
    // and cannot complete a preceding operand's scratch monotype.
    let admission = crate::types::admission::admit(
        arity_matches,
        accepted,
        arguments.types(),
        &Default::default(),
        context.adts,
    );
    #[cfg(test)]
    crate::types::admission::assert_agreement("private monomorphic", accepted, &admission);
    if admission.is_some() {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
    }
    arguments.rejected_value
}

fn private_arity_matches(params: &[Type], variadic: Option<&Type>, args: &[Expr]) -> bool {
    args.len() >= params.len() && (variadic.is_some() || args.len() == params.len())
}

struct FixedPrivateArguments<'a> {
    comparisons: Vec<(&'a Type, Type)>,
    complete: bool,
    rejected_value: ValueRefusal,
}

impl FixedPrivateArguments<'_> {
    fn types(&self) -> impl Iterator<Item = (&Type, &Type)> {
        self.comparisons
            .iter()
            .map(|(param, actual)| (*param, actual))
    }
}

// Monomorphic and row-bound calls both retain value rejection independently
// of whether argument types fully establish admission. Keep the original
// parameter for comparison after any call-bound row has been substituted.
fn check_fixed_private_arguments<'a>(
    params: &'a [Type],
    variadic: Option<&'a Type>,
    row: Option<&str>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> FixedPrivateArguments<'a> {
    let mut checked = FixedPrivateArguments {
        comparisons: Vec::with_capacity(args.len()),
        complete: true,
        rejected_value: ValueRefusal::None,
    };
    for (index, arg) in args.iter().enumerate() {
        let Some(param) = params.get(index).or(variadic) else {
            checked.rejected_value |= context.infer_outcome(arg, None).argument_refusal();
            continue;
        };
        let outcome = if let Some(row) = row {
            let masked = crate::effect_rows::mask_call_bound_effect_row(param, row);
            context.infer_expected_outcome(arg, &masked)
        } else {
            context.infer_expected_outcome(arg, param)
        };
        checked.rejected_value |= outcome.argument_refusal();
        checked.complete &= outcome.is_complete_argument();
        checked.comparisons.push((param, outcome.ty));
    }
    checked
}
