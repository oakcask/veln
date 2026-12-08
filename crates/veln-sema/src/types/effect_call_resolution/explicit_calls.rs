use super::callable_effects::instantiate_callable_effect_rows;
use super::*;

pub(in crate::types) fn instantiate_explicit_call_effects(
    instance: &crate::call_resolution::generic::ExplicitCallType,
    signature: &FunctionSignature,
    args: EffectCallArguments<'_>,
    context: &ExprEffectContext<'_>,
) -> Option<(Vec<String>, EffectCallContext)> {
    instantiate_callable_effect_rows(
        &instance.params,
        None,
        &instance.result,
        &signature.effects,
        args,
        context,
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
        );
    }
    context
        .explicit_calls
        .get(callee, context.current_module, context.current_package)
        .cloned()
}
