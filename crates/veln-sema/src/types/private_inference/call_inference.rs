use super::*;
use crate::adt::descriptors::AdtPayloadField;
use crate::aggregate_type_join::ConstructorTypeArgConstraints;
use crate::effect_rows::{
    call_bound_effect_row, instantiate_effect_rows_in_type, mask_call_bound_effect_row,
    solve_call_bound_effect_row,
};

pub(crate) fn infer_private_signature_call_type(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    if matches!(callee.kind, ExprKind::TypeApply { .. }) {
        return infer_private_explicit_call(callee, args, context).unwrap_or(Type::Unknown);
    }
    let ExprKind::NamePath { segments, .. } = &callee.kind else {
        return Type::Unknown;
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
    if let Some(constructor) = private_payload_constructor(segments, expected, context) {
        return infer_private_constructor_call(constructor, args, expected, context);
    }
    if let Some(return_type) =
        infer_private_declared_signature_call(segments, args, expected, context)
    {
        return return_type;
    }
    if let Some(return_type) = private_declared_call_return(segments, context) {
        return return_type.clone();
    }
    infer_private_prelude_call(segments, args, expected, context).unwrap_or(Type::Unknown)
}

// Keep lexical callable cloning out of the recursive declared-call frame.
fn infer_private_binding_call(
    index: usize,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let binding = &context.bindings[index];
    if let Some(scheme) = binding.generic_scheme.clone() {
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
) -> Type {
    let before = *context.failures;
    let result = if let Type::Function {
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
        context.bindings.begin_inference_transaction();
        if args.len() < params.len() || (variadic.is_none() && args.len() != params.len()) {
            *context.failures += 1;
        }
        for (index, arg) in args.iter().enumerate() {
            if let Some(param) = params.get(index).or(variadic.as_deref()) {
                context.infer_expected_outcome(arg, param);
            } else {
                context.infer_outcome(arg, None);
            }
        }
        *return_type
    } else {
        context.bindings.begin_inference_transaction();
        *context.failures += 1;
        for arg in args {
            context.infer_outcome(arg, None);
        }
        Type::Unknown
    };
    if *context.failures == before {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
    }
    result
}

fn infer_private_declared_signature_call(
    segments: &[String],
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    let signature = private_declared_call_signature(segments, context)?.clone();
    if !signature.type_parameters.is_empty()
        && context
            .signatures_by_path?
            .explicit_calls
            .supports_inference(&signature)
        && !matches!(segments, [name] if context.bindings.iter().any(|binding| binding.name == *name))
    {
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
) -> Type {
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
    let arity_matches = args.len() >= signature.params.len()
        && (signature.variadic.is_some() || args.len() == signature.params.len());
    if !arity_matches {
        *context.failures += 1;
    }
    for (arg, param) in args.iter().zip(&signature.params) {
        context.infer_expected_outcome(arg, param);
    }
    if let Some(variadic) = &signature.variadic {
        for arg in args.iter().skip(signature.params.len()) {
            context.infer_expected_outcome(arg, variadic);
        }
    } else {
        for arg in args.iter().skip(signature.params.len()) {
            context.infer_outcome(arg, None);
        }
    }
    signature.return_type
}

// A row-bearing callable uses the same admission order as body checking and
// the read-only effect query. Mask only the call-bound row while gathering real
// argument evidence, solve across all arguments, then check substituted types.
// Completion belongs to the whole call, never to a tentative argument probe.
fn infer_private_row_call(
    params: &[Type],
    variadic: Option<&Type>,
    return_type: &Type,
    row: &str,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let before = *context.failures;
    context.bindings.begin_inference_transaction();
    let mut accepted =
        args.len() >= params.len() && (variadic.is_some() || args.len() == params.len());
    let mut comparisons = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        let Some(param) = params.get(index).or(variadic) else {
            context.infer_outcome(arg, None);
            continue;
        };
        let masked = mask_call_bound_effect_row(param, row);
        let outcome = context.infer_expected_outcome(arg, &masked);
        accepted &= outcome.accepted && outcome.may_contribute && outcome.ty != Type::Unknown;
        comparisons.push((param, outcome.ty));
    }
    let substitutions = solve_call_bound_effect_row(
        Some(row),
        comparisons.iter().map(|(param, actual)| (*param, actual)),
    );
    accepted &= *context.failures == before
        && comparisons.iter().all(|(param, actual)| {
            crate::type_relations::is_assignable_with_registry(
                &instantiate_effect_rows_in_type(param, &substitutions),
                actual,
                context.adts,
            )
        });
    if accepted {
        context.bindings.commit_inference_transaction();
        instantiate_effect_rows_in_type(return_type, &substitutions)
    } else {
        context.bindings.rollback_inference_transaction();
        *context.failures += 1;
        context.accepted = false;
        Type::Unknown
    }
}

fn infer_private_prelude_call(
    segments: &[String],
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
    let name = segments.last()?;
    let (params, return_type) = crate::prelude::prelude_signature(name, expected)?;
    if args.len() != params.len() {
        *context.failures += 1;
    }
    for (arg, param) in args.iter().zip(params.iter()) {
        context.infer_expected_outcome(arg, param);
    }
    for arg in args.iter().skip(params.len()) {
        context.infer_outcome(arg, None);
    }
    Some(return_type)
}

fn private_declared_call_signature<'a>(
    segments: &[String],
    context: &'a PrivateSignatureInferContext<'_, '_>,
) -> Option<&'a FunctionSignature> {
    let signatures = context.signatures_by_path?;
    match segments {
        [name] => signatures.get(&(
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
            signatures.get(&(
                use_decl.resolved_target().package,
                Some(use_decl.name.clone()),
                name.clone(),
            ))
        }),
        _ => None,
    }
}

fn private_payload_constructor<'a>(
    segments: &[String],
    expected: Option<&Type>,
    context: &PrivateSignatureInferContext<'a, '_>,
) -> Option<AdtConstructor<'a>> {
    let expected_constructor = (segments.len() == 1)
        .then_some(expected)
        .flatten()
        .and_then(|expected| {
            context
                .adts
                .descriptor_for_type_prefer_module(expected, context.current_module)
        })
        .and_then(|descriptor| {
            context.adts.constructor_for_descriptor(
                segments,
                descriptor,
                context.current_module,
                context.uses,
            )
        })
        .filter(|constructor| !constructor.variant.payload_fields.is_empty());
    let ordinary_constructor =
        match context
            .adts
            .constructor(segments, context.current_module, context.uses)
        {
            ConstructorLookup::Found(constructor) => Some(constructor),
            ConstructorLookup::Ambiguous | ConstructorLookup::Missing => None,
        };
    expected_constructor.or(ordinary_constructor)
}

fn infer_private_constructor_call(
    constructor: AdtConstructor<'_>,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let failure_count = *context.failures;
    context.bindings.begin_inference_transaction();
    if args.len() != constructor.variant.payload_fields.len() {
        *context.failures += 1;
    }
    let mut type_args = ConstructorTypeArgConstraints::new(constructor);
    for (index, arg) in args.iter().enumerate() {
        infer_private_constructor_payload(
            constructor,
            index,
            arg,
            expected,
            &mut type_args,
            context,
        );
    }
    let inferred_type_args = type_args.finish(expected, constructor);
    if *context.failures == failure_count {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
    }
    adt::refined_constructed_type_from_args(constructor, &inferred_type_args)
}

fn infer_private_constructor_payload(
    constructor: AdtConstructor<'_>,
    index: usize,
    arg: &Expr,
    expected: Option<&Type>,
    type_args: &mut ConstructorTypeArgConstraints,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    let payload_context =
        private_constructor_payload_context(constructor, index, arg, expected, type_args, context);
    let field = payload_context.field;
    let plan = PrivatePayloadInferencePlan::new(
        expected.is_some() && !context.expected_is_admitted,
        field,
        &payload_context.expected,
    );
    let Some(inferred_actual) = plan.infer(arg, &payload_context.expected, context) else {
        return;
    };
    if !admitted_payload_accepts_inferred(
        payload_context.admitted_direct.as_ref(),
        &inferred_actual,
        context.adts,
    ) {
        *context.failures += 1;
        return;
    }
    if expected.is_some()
        && !context.expected_is_admitted
        && !crate::type_relations::is_assignable_nested_with_registry(
            &payload_context.expected,
            &inferred_actual,
            context.adts,
        )
        && !unification::is_direct_variant_carrier(&payload_context.expected, &inferred_actual)
    {
        *context.failures += 1;
        return;
    }
    let merge_invariant =
        crate::type_relations::is_assignable_nested_with_registry(
            &payload_context.expected,
            &inferred_actual,
            context.adts,
        ) || unification::is_direct_variant_carrier(&payload_context.expected, &inferred_actual);
    if plan.unresolved_concrete_carrier
        && !merge_invariant
        && !type_args.payload_can_infer_without_context(constructor, index, context.adts)
    {
        *context.failures += 1;
        return;
    }
    if field.is_some()
        && type_args
            .contribute_payload(constructor, index, &inferred_actual, expected, context.adts)
            .is_err()
    {
        *context.failures += 1;
    }
}

struct PrivatePayloadContext<'a> {
    field: Option<&'a AdtPayloadField>,
    expected: Type,
    admitted_direct: Option<Type>,
}

fn private_constructor_payload_context<'a>(
    constructor: AdtConstructor<'a>,
    index: usize,
    arg: &Expr,
    expected: Option<&Type>,
    type_args: &ConstructorTypeArgConstraints,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> PrivatePayloadContext<'a> {
    let field = constructor.variant.payload_fields.get(index);
    let payload_infers_without_context =
        type_args.payload_can_infer_without_context(constructor, index, context.adts);
    let immediately_independent = (expected.is_none() || context.expected_is_admitted)
        && field.is_some()
        && payload_infers_without_context
        && crate::aggregate_type_join::expression_is_immediately_context_free(
            arg,
            context.adts,
            context.current_module,
            context.uses,
            &|name| context.projection_local_context(name),
        );
    let admitted_payload_context = admitted_private_payload_context(
        immediately_independent,
        constructor,
        index,
        expected,
        type_args,
        context,
    );
    let sole_direct_payload = index == 0
        && constructor.variant.payload_fields.len() == 1
        && field.is_some_and(|field| matches!(field.ty, AdtPayloadType::TypeParameter(_)));
    let projected_payload_context =
        if expected.is_some() && (!context.expected_is_admitted || sole_direct_payload) {
            admitted_payload_context.clone()
        } else {
            crate::aggregate_type_join::expression_admitted_context(
                arg,
                &admitted_payload_context,
                context.adts,
                context.current_module,
                context.uses,
                &|name| context.projection_local_context(name),
            )
        };
    let direct_payload_joins_independently = immediately_independent
        || (field.is_some()
            && payload_infers_without_context
            && projected_payload_context == Type::Unknown);
    let admitted_direct = (context.expected_is_admitted
        && matches!(
            field.map(|field| &field.ty),
            Some(AdtPayloadType::TypeParameter(_))
        )
        && projected_payload_context == Type::Unknown
        && admitted_payload_context != Type::Unknown)
        .then(|| admitted_payload_context.clone());
    let expected = if direct_payload_joins_independently {
        Type::Unknown
    } else if projected_payload_context == Type::Unknown {
        admitted_payload_context
    } else {
        projected_payload_context
    };
    PrivatePayloadContext {
        field,
        expected,
        admitted_direct,
    }
}

fn admitted_private_payload_context(
    immediately_independent: bool,
    constructor: AdtConstructor<'_>,
    index: usize,
    expected: Option<&Type>,
    type_args: &ConstructorTypeArgConstraints,
    context: &PrivateSignatureInferContext<'_, '_>,
) -> Type {
    if immediately_independent {
        Type::Unknown
    } else if context.expected_is_admitted {
        let mut local = type_args.payload_expected(None, constructor, index);
        if type_has_unknown(&local) {
            let admitted = type_args.payload_expected(expected, constructor, index);
            adt::merge_type_holes(&mut local, &admitted);
        }
        local
    } else {
        type_args.payload_expected(expected, constructor, index)
    }
}

fn admitted_payload_accepts_inferred(
    admitted: Option<&Type>,
    inferred: &Type,
    adts: &AdtRegistry,
) -> bool {
    admitted.is_none_or(|admitted| {
        inferred == admitted
            || crate::aggregate_type_join::AggregateTypeJoin::new(adts, admitted).is_some_and(
                |mut joined| joined.try_join(adts, inferred) && joined.has_resolved_result(),
            )
    })
}

struct PrivatePayloadInferencePlan {
    widens_aggregate_member: bool,
    direct_joining_parameter: bool,
    unresolved_concrete_carrier: bool,
}

impl PrivatePayloadInferencePlan {
    fn new(
        has_expected_type: bool,
        field: Option<&AdtPayloadField>,
        payload_expected: &Type,
    ) -> Self {
        let direct_joining_parameter =
            field.is_some_and(|field| matches!(field.ty, AdtPayloadType::TypeParameter(_)));
        let concrete_payload =
            field.is_some_and(|field| matches!(field.ty, AdtPayloadType::Concrete(_)));
        let payload_has_unknown = payload_expected.contains_unknown();
        Self {
            widens_aggregate_member: has_expected_type
                || (field.is_some() && !direct_joining_parameter && !payload_has_unknown),
            direct_joining_parameter,
            unresolved_concrete_carrier: concrete_payload && payload_has_unknown,
        }
    }

    fn infer(
        &self,
        arg: &Expr,
        payload_expected: &Type,
        context: &mut PrivateSignatureInferContext<'_, '_>,
    ) -> Option<Type> {
        let outcome = if self.direct_joining_parameter
            || payload_expected == &Type::Unknown
            || self.unresolved_concrete_carrier
        {
            context.infer_outcome(arg, item_type_unknown_as_none(payload_expected))
        } else {
            context.infer_nested_expected_outcome(arg, payload_expected)
        };
        outcome.may_contribute.then(|| {
            if self.widens_aggregate_member {
                inferred_private_aggregate_member_type(outcome.ty, payload_expected, context.adts)
            } else {
                outcome.ty
            }
        })
    }
}

fn private_declared_call_return<'a>(
    segments: &[String],
    context: &'a PrivateSignatureInferContext<'_, '_>,
) -> Option<&'a Type> {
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
) -> Option<Type> {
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
    let instance = if let Some(binding) = local {
        explicit.scheme_instance(
            callee,
            binding.generic_scheme.as_deref()?,
            context.current_module,
            context.current_package,
        )?
    } else {
        explicit
            .get(callee, context.current_module, context.current_package)?
            .clone()
    };
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    if args.len() != instance.params.len() {
        *context.failures += 1;
    }
    for (index, arg) in args.iter().enumerate() {
        if let Some(param) = instance.params.get(index) {
            context.infer_expected_outcome(arg, param);
        } else {
            context.infer_outcome(arg, None);
        }
    }
    if *context.failures == failures {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
    }
    Some(instance.result)
}

fn infer_private_ordinary_call(
    signature: &FunctionSignature,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let arguments = args.iter().collect::<Vec<_>>();
    if let Some(progress) =
        infer_private_ordinary_instance(signature, &arguments, expected, context)
    {
        context.accepted &= progress.complete || progress.result_only_pending;
        if context.retry_generic_arguments {
            progress.into_result_type()
        } else {
            progress.instance.result
        }
    } else {
        Type::Unknown
    }
}

// One call owns one binding journal across argument queries and retries. Both
// private result inference and effect acceptance must see the same completed
// monotypes, including transparent alias groups.
pub(super) fn infer_private_ordinary_instance(
    signature: &FunctionSignature,
    args: &[&Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<crate::call_resolution::generic::InstanceProgress> {
    let before = *context.failures;
    context.bindings.begin_inference_transaction();
    let adts = context.adts;
    let instance = (args.len() == signature.params.len())
        .then(|| {
            crate::call_resolution::generic::infer_instance_with_evidence(
                signature,
                expected,
                adts,
                context.retry_generic_arguments,
                |index, param, retry| {
                    let previous = std::mem::replace(&mut context.retry_generic_arguments, retry);
                    let before = *context.failures;
                    let accepted = std::mem::replace(&mut context.accepted, true);
                    context.bindings.begin_inference_transaction();
                    let outcome = context
                        .infer_outcome(args[index], (param != &Type::Unknown).then_some(param));
                    context.retry_generic_arguments = previous;
                    context.accepted = accepted;
                    if !retry || (outcome.ty.contains_unknown() && *context.failures == before) {
                        context.bindings.rollback_inference_transaction();
                    } else {
                        context.bindings.commit_inference_transaction();
                    }
                    if !retry {
                        *context.failures = before;
                    }
                    outcome.may_contribute.then_some(
                        crate::call_resolution::generic::InstanceArgument {
                            ty: outcome.ty,
                            accepted: outcome.accepted,
                        },
                    )
                },
            )
        })
        .flatten();
    if let Some(progress) = instance
        && *context.failures == before
    {
        if progress.complete && context.retry_generic_arguments {
            context.bindings.commit_inference_transaction();
        } else {
            context.bindings.rollback_inference_transaction();
        }
        Some(progress)
    } else {
        context.bindings.rollback_inference_transaction();
        *context.failures += 1;
        None
    }
}
