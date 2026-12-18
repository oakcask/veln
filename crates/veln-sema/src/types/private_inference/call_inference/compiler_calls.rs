use super::*;

// Compiler-known calls use the same signatures as the body checker, whether
// their type arguments are written or inferred. Only checked operands can
// contribute a result or complete an enclosing call's bindings.
pub(super) fn infer_private_compiler_known_call(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<PrivateExprInference> {
    let signature = private_concurrency_signature(callee, args, expected, context)?;
    if context.concurrency_shapes.probing {
        // A nested signature query supplies shape only, never admission.
        return Some(PrivateExprInference::successful(signature.return_type));
    }
    // A recovery signature does not establish that written type arguments
    // resolved. Check their owner-validated snapshot just as for schemes.
    let annotations_accepted = !matches!(callee.kind, ExprKind::TypeApply { .. })
        || context.signatures_by_path.is_some_and(|signatures| {
            signatures.explicit_calls.arguments.contains_key(
                &crate::types::call_query_facts::ExplicitCallSite::new(
                    callee,
                    context.current_module,
                    context.current_package,
                ),
            )
        });
    context.bindings.begin_inference_transaction();
    let outcome = infer_private_fixed_call(
        &signature.params,
        None,
        signature.return_type,
        args,
        context,
    );
    if annotations_accepted && context.accepted {
        context.bindings.commit_inference_transaction();
    } else {
        context.bindings.rollback_inference_transaction();
        context.accepted = false;
    }
    Some(outcome)
}

fn private_concurrency_signature(
    callee: &Expr,
    args: &[Expr],
    expected: Option<&Type>,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Option<crate::call_resolution::TypeCallSignature> {
    let segments = callee.callee_name_path()?;
    if !crate::effects::is_concurrency_call(segments)
        || !matches!(
            private_declared_call_lookup(segments, context),
            crate::types::signatures::FunctionLookup::Missing
        )
    {
        return None;
    }
    let first = args
        .first()
        .map(|arg| private_concurrency_input_shape(arg, context));
    if matches!(callee.kind, ExprKind::TypeApply { .. }) {
        crate::call_resolution::type_applied_concurrency_signature(
            callee,
            expected,
            first.as_ref(),
            |ty| context.canonicalize_annotation_type(ty),
        )
    } else {
        let second = if crate::effects::receive_uses_second_input(segments) {
            args.get(1)
                .map(|arg| private_concurrency_input_shape(arg, context))
        } else {
            None
        };
        crate::call_resolution::inferred_concurrency_signature(
            callee,
            expected,
            crate::effects::receive_evidence(segments, first.as_ref(), second.as_ref()),
        )
    }
}

// Memoize disposable handle shapes in the current lexical state. A nested
// call chain can supply evidence to each enclosing call without replaying the
// remaining chain at every level. This cache never supplies argument admission.
#[derive(Default)]
pub(in crate::types::private_inference) struct ConcurrencyInputShapes {
    pub(in crate::types::private_inference) probing: bool,
    inputs: std::collections::HashMap<(veln_ast::NodeId, bool, bool), ConcurrencyInputShape>,
}

type BindingStamp = (crate::semantic_model::BindingIdentity, usize, usize, usize);

struct ConcurrencyInputShape {
    stamp: BindingStamp,
    ty: Type,
}

fn private_concurrency_input_shape(
    arg: &Expr,
    context: &mut PrivateSignatureInferContext<'_, '_>,
) -> Type {
    let key = (arg.node_id, context.in_defer, context.numeric_shape_only);
    let stamp = context.bindings.numeric_input_stamp();
    if let Some(shape) = context.concurrency_shapes.inputs.get(&key)
        && shape.stamp == stamp
    {
        return shape.ty.clone();
    }
    let was_probing = std::mem::replace(&mut context.concurrency_shapes.probing, true);
    let accepted = context.accepted;
    let divisor_refused = context.divisor_refused;
    let failures = *context.failures;
    context.bindings.begin_inference_transaction();
    let ty = context.infer(arg, None);
    context.bindings.rollback_inference_transaction();
    context.accepted = accepted;
    context.divisor_refused = divisor_refused;
    *context.failures = failures;
    context.concurrency_shapes.probing = was_probing;
    if stamp == context.bindings.numeric_input_stamp() {
        context.concurrency_shapes.inputs.insert(
            key,
            ConcurrencyInputShape {
                stamp,
                ty: ty.clone(),
            },
        );
    }
    ty
}
