use super::callable_effects::instantiate_callable_effect_rows_with_row;
use super::*;

pub(in crate::types) fn instantiate_explicit_call_effects(
    instance: &crate::call_resolution::generic::ExplicitCallType,
    signature: &FunctionSignature,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
    expected: Option<&Type>,
) -> Option<(Vec<String>, EffectCallContext)> {
    if !instance.recursive_instance_accepted {
        // The body rejects this target before parameter checking and checks
        // arguments independently. Do not invent fixed parameter context here.
        return None;
    }
    // Signature effects can grow during private effect inference. Use the current
    // declaration, never an effect snapshot from the pre-inference type index.
    let rows = instance
        .call_bound_row
        .as_ref()
        .and_then(|row| {
            call_bound_effect_row(
                &signature.params,
                None,
                &signature.return_type,
                &signature.effects,
            )
            .map(|declared| (declared, vec![format!("...{row}")]))
        })
        .into_iter()
        .collect();
    let effects = crate::effect_rows::instantiate_effect_rows(&signature.effects, &rows);
    instantiate_callable_effect_rows_with_row(
        instance.params.as_type_args(),
        None,
        &effects,
        instance.call_bound_row.as_deref(),
        args,
        context,
        expected
            .filter(|_| instance.call_bound_row.is_some())
            .map(|expected| (instance.result.as_type(), expected)),
    )
}

pub(in crate::types) fn explicit_effect_instance(
    callee: &Expr,
    context: &ExprEffectContext<'_>,
) -> Option<crate::call_resolution::generic::ExplicitCallType> {
    let segments = callee.callee_name_path()?;
    if let [name] = segments
        && let Some(binding) = context
            .bindings
            .iter()
            .rev()
            .find(|binding| binding.name == *name)
    {
        return context.explicit_calls.scheme_instance(
            callee,
            binding.generic_scheme.as_deref()?,
            context.current_module,
            context.current_package,
            context.bindings.caller(),
        );
    }
    context
        .explicit_calls
        .get(callee, context.current_module, context.current_package)
        .cloned()
}
