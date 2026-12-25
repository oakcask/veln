use super::*;
use crate::effects::{HTTP2_JOIN_ARITY, http2_join_signature};
use crate::source_less_lookup::prelude_builtin_module;
use crate::standard_symbols::HTTP2_JOIN_WITH_NETWORK_CLEANUP;

pub(super) fn is_http2_join_path(segments: &[String]) -> bool {
    matches!(segments, [module, name]
        if module == prelude_builtin_module() && name == HTTP2_JOIN_WITH_NETWORK_CLEANUP)
}

impl ExprEffectCollector<'_, '_, '_> {
    pub(super) fn collect_http2_join_effects(
        &mut self,
        args: EffectCallArguments<'_>,
        effects: &[&str],
    ) -> Option<EffectCallContext> {
        let mut arguments = args.iter();
        let arguments: [&Expr; HTTP2_JOIN_ARITY] =
            [arguments.next()?, arguments.next()?, arguments.next()?];
        let mut bindings = capture_private_bindings(arguments, self.context.bindings);
        if let Some((mut params, admission)) =
            checked_http2_join_effect_context(&arguments, &mut bindings, self.context)
        {
            for effect in effects {
                push_unique_effect(self.inferred, effect);
            }
            params[0] = Type::Unknown;
            return Some(
                EffectCallContext::admitted(params.into(), Some(bindings), &admission)
                    .with_http2_arguments(),
            );
        }
        // A rejected invocation keeps the fixed contexts for evaluating its
        // arguments, but does not publish scratch completions or effects.
        let (mut params, _) = http2_join_signature::<Type>(None);
        params[0] = Type::Unknown;
        Some(EffectCallContext::parameters(params.into()).with_http2_arguments())
    }
}
