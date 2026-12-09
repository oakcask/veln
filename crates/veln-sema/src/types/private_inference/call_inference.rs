use super::call_site_resolution::private_payload_constructor;
use super::*;
use crate::adt::descriptors::AdtPayloadField;
use crate::aggregate_type_join::ConstructorTypeArgConstraints;
use crate::effect_rows::call_bound_effect_row;

mod ordinary_calls;
use ordinary_calls::infer_private_ordinary_call;
pub(super) use ordinary_calls::infer_private_ordinary_instance;

mod row_calls;
use row_calls::infer_private_row_call;

pub(crate) fn infer_private_signature_call_type(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    context.bindings.record_defer_reference(callee);
    if matches!(callee.kind, ExprKind::TypeApply { .. }) {
        return infer_private_explicit_call(callee, args, context)
            .or_else(|| infer_private_compiler_known_call(callee, args, expected, context))
            .unwrap_or_else(|| {
                context.accepted = false;
                Type::Unknown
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
    if let Some(constructor) = private_payload_constructor(
        segments,
        expected,
        context.current_module,
        context.uses,
        context.adts,
    ) {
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
    infer_private_prelude_call(segments, args, expected, context).unwrap_or_else(|| {
        // A missing callee is not an incomplete lexical monotype. Retain an
        // unknown for recovery, but do not admit the containing argument.
        context.accepted = false;
        Type::Unknown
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
    let handle = args.first().map(|arg| context.infer(arg, None));
    let signature = crate::call_resolution::type_applied_concurrency_signature(
        callee,
        expected,
        handle.as_ref(),
        |ty| {
            canonicalize_private_annotation_type(
                ty,
                context.uses,
                context.current_module,
                context.current_package,
                context.adts,
                context.type_parameters,
            )
        },
    )?;
    context.accepted &= args.len() == signature.params.len();
    for (index, arg) in args.iter().enumerate() {
        if let Some(param) = signature.params.get(index) {
            context.infer_expected_outcome(arg, param);
        } else {
            context.infer_outcome(arg, None);
        }
    }
    Some(signature.return_type)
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
        if !context
            .signatures_by_path
            .is_some_and(|signatures| signatures.explicit_calls.supports_inference(&scheme))
        {
            context.accepted = false;
            return Type::Unknown;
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
) -> Type {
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
        infer_private_monomorphic_arguments(&params, variadic.as_deref(), args, context);
        *return_type
    } else {
        context.bindings.begin_inference_transaction();
        *context.failures += 1;
        for arg in args {
            context.infer_outcome(arg, None);
        }
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
        Type::Unknown
    }
}

fn infer_private_declared_signature_call(
    segments: &[String],
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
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
            return Some(Type::Unknown);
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
    infer_private_monomorphic_arguments(
        &signature.params,
        signature.variadic.as_ref(),
        args,
        context,
    );
    signature.return_type
}

fn infer_private_prelude_call(
    segments: &[String],
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<Type> {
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
    infer_private_monomorphic_arguments(&params, None, args, context);
    Some(return_type)
}

fn private_declared_call_signature<'a>(
    segments: &[String],
    context: &'a PrivateSignatureInferContext<'_, '_>,
) -> Option<&'a FunctionSignature> {
    if let Some(declarations) = context.effect_declarations {
        // The effect boundary carries the same owner and companion access as
        // body checking. A failed resolution is conclusive, not a reason to
        // fall back to an unfiltered private signature/return map.
        return declarations.functions.declared_function(segments);
    }
    private_call_site_declared_signature(
        segments,
        context.current_module,
        context.current_package,
        context.uses,
        context.signatures_by_path?,
    )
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
        if local.contains_unknown() {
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
) -> Option<Type> {
    let instance = private_explicit_call_type(callee, context)?.into_owned();
    // A shape query still advances valid argument completion in its scratch
    // lexical state: this call may precede another use in a block. Keep the
    // fixed result separately so value/row rejection cannot erase its shape.
    let independent_result = context.numeric_shape_only.then(|| instance.result.clone());
    if let Some(row) = &instance.call_bound_row {
        let result =
            infer_private_row_call(&instance.params, None, &instance.result, row, args, context);
        return Some(independent_result.unwrap_or(result));
    }
    infer_private_monomorphic_arguments(&instance.params, None, args, context);
    Some(instance.result)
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
        )?))
    } else {
        explicit
            .get(callee, context.current_module, context.current_package)
            .map(std::borrow::Cow::Borrowed)
    }
}

// Argument admission owns the transaction independently of fixed-result shape
// discovery. A rejected argument must not complete a preceding scratch local.
fn infer_private_monomorphic_arguments(
    params: &[Type],
    variadic: Option<&Type>,
    args: &[Expr],
    context: &mut PrivateSignatureInferContext<'_, '_>,
) {
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let mut accepted =
        args.len() >= params.len() && (variadic.is_some() || args.len() == params.len());
    if !accepted {
        *context.failures += 1;
    }
    for (index, arg) in args.iter().enumerate() {
        let outcome = if let Some(param) = params.get(index).or(variadic) {
            context.infer_expected_outcome(arg, param)
        } else {
            context.infer_outcome(arg, None)
        };
        accepted &= outcome.accepted && outcome.may_contribute && outcome.ty != Type::Unknown;
    }
    // A refusal already diagnosed by name/type-application validation may not
    // increment this query's failure counter. It still rejects the whole call
    // and cannot complete a preceding operand's scratch monotype.
    if accepted && *context.failures == failures {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
    }
}
