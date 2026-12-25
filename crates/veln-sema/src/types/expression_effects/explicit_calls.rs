use super::*;

impl ExprEffectCollector<'_, '_, '_> {
    pub(super) fn collect_explicit_generic_effects(
        &mut self,
        callee: &Expr,
        signature: &FunctionSignature,
        args: EffectCallArguments<'_>,
        expected: Option<&Type>,
    ) -> Option<EffectCallContext> {
        let Some(instance) = explicit_effect_instance(callee, self.context) else {
            // Recover only the parameter-checking path admitted by the
            // body, preserving individually known written substitutions.
            let arguments = self.context.explicit_calls.recovery_arguments(
                callee,
                signature,
                self.context.current_module,
                self.context.current_package,
                self.context.bindings.caller(),
            )?;
            return Some(recovered_explicit_argument_context(
                signature,
                arguments,
                args.len(),
            ));
        };
        if instance.target_name != signature.target_name {
            return None;
        }
        let (effects, call) =
            instantiate_explicit_call_effects(&instance, signature, args, self.context, expected)?;
        self.push_all(&effects);
        Some(call)
    }
}
