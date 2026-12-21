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
    let lexical = match callee.callee_name_path() {
        Some([name]) => context.bindings.visible_index(name),
        _ => None,
    }
    .map(|index| &context.bindings[index]);
    let refused_callee =
        lexical.is_some_and(|binding| binding.private_recovery_only.has_recovery());
    let rejected_selection = lexical
        .and_then(|binding| binding.private_selected_constraints.as_ref())
        .is_some_and(|fact| fact.has_recovery());
    let divisor_callee = lexical.and_then(|binding| {
        std::iter::once(&binding.private_recovery_only)
            .chain(binding.private_selected_constraints.as_ref())
            .find(|fact| fact.has_divisor_refusal())
            .map(|fact| fact.required())
    });
    if let Some(refusal) = divisor_callee {
        // Check independent operands, but invoking a value that was never
        // produced cannot commit any argument completion or yield a value.
        context.bindings.begin_inference_transaction();
        let outcome = infer_private_non_constructor_call(callee, args, expected, context);
        context.bindings.rollback_inference_transaction();
        return outcome.with_required_input_refusal(refusal);
    }
    let mut outcome = infer_private_non_constructor_call(callee, args, expected, context);
    if refused_callee && !context.accepted {
        outcome = outcome.with_rejected_result(true);
    }
    // Failure to select an explicit instance withholds its type evidence. An
    // independently typed alternative can still contribute unless a required
    // input evaluation was itself refused.
    if rejected_selection
        || (matches!(callee.kind, ExprKind::TypeApply { .. }) && !context.accepted)
    {
        outcome.selected_constraints = Some(crate::semantic_model::ResultRecovery::whole(true));
    }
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
            .or_else(|| {
                infer_private_compiler_known_call(callee, args, expected, context).map(|ty| {
                    PrivateExprInference::successful(ty).with_rejected_result(!context.accepted)
                })
            })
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
) -> Option<Type> {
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
    infer_private_monomorphic_arguments(&signature.params, None, args, context);
    if annotations_accepted && context.accepted {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
    }
    Some(signature.return_type)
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
        for arg in args {
            context.infer_outcome(arg, None);
        }
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
        PrivateExprInference::successful(Type::Unknown)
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
        return infer_private_explicit_recovery(callee, args, context)
            .map(PrivateExprInference::successful);
    };
    // A shape query still advances valid argument completion in its scratch
    // lexical state: this call may precede another use in a block. Keep the
    // fixed result separately so value/row rejection cannot erase its shape.
    let independent_result = context
        .numeric_shape_only
        .then(|| instance.result.as_type().clone());
    if !instance.recursive_instance_accepted {
        infer_rejected_explicit_arguments(args, None, context);
        return Some(PrivateExprInference::successful(
            independent_result.unwrap_or(Type::Unknown),
        ));
    }
    let mut outcome = if let Some(row) = &instance.call_bound_row {
        infer_private_row_call(&instance.params, None, &instance.result, row, args, context)
    } else {
        infer_private_fixed_call(
            &instance.params,
            None,
            instance.result.as_type().clone(),
            args,
            context,
        )
    };
    if let Some(ty) = independent_result {
        outcome.ty = ty;
    }
    Some(outcome)
}

fn infer_private_explicit_recovery(
    callee: &Expr,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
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
    infer_rejected_explicit_arguments(
        args,
        recovered.as_ref().map(|(params, _)| params.as_slice()),
        context,
    );
    Some(recovered.map_or(Type::Unknown, |(_, result)| result))
}

fn infer_rejected_explicit_arguments(
    args: &[Expr],
    params: Option<&[Type]>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    context.bindings.begin_inference_transaction();
    for (index, arg) in args.iter().enumerate() {
        context.infer_outcome(arg, params.and_then(|params| params.get(index)));
    }
    context.bindings.rollback_inference_transaction();
    context.accepted = false;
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
    let refusals = infer_private_monomorphic_arguments(params, variadic, args, context);
    PrivateExprInference {
        recovery_only: refusals,
        ..PrivateExprInference::successful(return_type)
    }
}

// Argument admission owns the transaction independently of fixed-result shape
// discovery. A rejected argument must not complete a preceding scratch local.
fn infer_private_monomorphic_arguments(
    params: &[Type],
    variadic: Option<&Type>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> crate::semantic_model::ResultRecovery {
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
    arguments.result_refusal()
}

fn private_arity_matches(params: &[Type], variadic: Option<&Type>, args: &[Expr]) -> bool {
    args.len() >= params.len() && (variadic.is_some() || args.len() == params.len())
}

struct FixedPrivateArguments<'a> {
    comparisons: Vec<(&'a Type, Type)>,
    complete: bool,
    rejected_value: bool,
    divisor_refused: bool,
}

impl FixedPrivateArguments<'_> {
    fn note_refusal(&mut self, actual: &PrivateExprInference) {
        self.rejected_value |= actual.has_rejected_value();
        self.divisor_refused |= actual.value_has_divisor_refusal()
            || (!actual.accepted && actual.divisor_refusals.present);
    }

    fn result_refusal(&self) -> crate::semantic_model::ResultRecovery {
        if self.divisor_refused {
            crate::semantic_model::ResultRecovery::divisor()
        } else {
            crate::semantic_model::ResultRecovery::whole(self.rejected_value)
        }
    }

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
        rejected_value: false,
        divisor_refused: false,
    };
    for (index, arg) in args.iter().enumerate() {
        let Some(param) = params.get(index).or(variadic) else {
            checked.note_refusal(&context.infer_outcome(arg, None));
            continue;
        };
        let outcome = if let Some(row) = row {
            let masked = crate::effect_rows::mask_call_bound_effect_row(param, row);
            context.infer_expected_outcome(arg, &masked)
        } else {
            context.infer_expected_outcome(arg, param)
        };
        checked.note_refusal(&outcome);
        checked.complete &= outcome.is_complete_argument();
        checked.comparisons.push((param, outcome.ty));
    }
    checked
}
