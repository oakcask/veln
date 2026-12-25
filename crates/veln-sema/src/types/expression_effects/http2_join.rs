use super::*;
use crate::effects::http2_join_signature;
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
        let arguments = args.iter().collect::<Vec<_>>();
        let mut bindings =
            capture_private_bindings(arguments.iter().copied(), self.context.bindings);
        let (admission, calls) =
            checked_http2_join_effect_context(&arguments, &mut bindings, self.context);
        if let Some((mut params, admission)) = admission {
            for effect in effects {
                push_unique_effect(self.inferred, effect);
            }
            params[0] = Type::Unknown;
            return Some(
                EffectCallContext::admitted(params.into(), Some(bindings), &admission)
                    .with_http2_argument_calls(calls),
            );
        }
        // A rejected invocation keeps the fixed contexts for evaluating its
        // arguments, but does not publish scratch completions or effects.
        let mut params = if args.len() == crate::effects::HTTP2_JOIN_ARITY {
            http2_join_signature::<Type>(None).0
        } else {
            vec![Type::Unknown; args.len()]
        };
        if let Some(worker) = params.first_mut() {
            *worker = Type::Unknown;
        }
        Some(EffectCallContext::parameters(params.into()).with_http2_argument_calls(calls))
    }
}
