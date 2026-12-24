use super::*;
use crate::effects::{HTTP2_JOIN_ARITY, http2_join_signature, prelude_effect_origin};
use crate::standard_symbols::HTTP2_JOIN_WITH_NETWORK_CLEANUP;

struct ResolvedPreludeCall {
    name: String,
    params: Vec<Type>,
    return_type: Type,
}

fn http2_join_arity_diagnostic(expr: &Expr, actual: usize) -> Diagnostic {
    Diagnostic::new(
        "core.call_arity_mismatch",
        Severity::Error,
        DiagnosticKind::Type,
        format!("call expects {HTTP2_JOIN_ARITY} argument(s), but got {actual}"),
        Some(expr.span.clone()),
        JsonValue::object([
            ("phase", JsonValue::string("type")),
            ("node_id", JsonValue::string(expr.node_id.display("expr"))),
            ("reason", JsonValue::string("call_arity_mismatch")),
            (
                "facts",
                JsonValue::object([
                    (
                        "expected_argument_count",
                        JsonValue::Number(HTTP2_JOIN_ARITY as i64),
                    ),
                    ("actual_argument_count", JsonValue::Number(actual as i64)),
                ]),
            ),
        ]),
    )
}

impl<'a> FunctionChecker<'a> {
    pub(super) fn infer_prelude_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return None;
        };
        let mut resolved = self.resolve_prelude_call(segments, args, expected)?;
        if resolved.name == HTTP2_JOIN_WITH_NETWORK_CLEANUP && args.len() != HTTP2_JOIN_ARITY {
            self.diagnostics
                .push(http2_join_arity_diagnostic(expr, args.len()));
            self.infer_unconstrained_arguments(args);
            return Some(Type::Unknown);
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = &mut self.observations {
            body.prelude_helpers
                .insert(callee.node_id, resolved.name.clone());
        }

        self.record_prelude_call_effects(segments, callee, args.len());
        self.infer_and_check_prelude_arguments(callee, args, &mut resolved);
        Some(resolved.return_type)
    }

    fn resolve_prelude_call(
        &mut self,
        segments: &[String],
        args: &[Expr],
        expected: Option<&ExpectedType>,
    ) -> Option<ResolvedPreludeCall> {
        let (name, params, return_type) = if let [name] = segments {
            if self.bare_name_is_shadowed(name) || self.bare_prelude_import_is_ambiguous(name) {
                return None;
            }
            let input_type = self.prelude_input_type(args, name);
            let (params, return_type) = prelude_signature_with_input(
                name,
                expected.map(|expected| &expected.ty),
                input_type.as_ref(),
            )?;
            (name.clone(), params, return_type)
        } else if let Some((name, params, return_type)) = segments.last().and_then(|name| {
            let input_type = self.prelude_input_type(args, name);
            qualified_prelude_signature_with_input(
                segments,
                expected.map(|expected| &expected.ty),
                input_type.as_ref(),
            )
        }) {
            (name, params, return_type)
        } else {
            segments.last().and_then(|name| {
                let input_type = self.prelude_input_type(args, name);
                qualified_prelude_builtin_signature_with_input_in_package(
                    segments,
                    expected.map(|expected| &expected.ty),
                    input_type.as_ref(),
                    self.function.package_name.as_deref(),
                )
            })?
        };
        Some(ResolvedPreludeCall {
            name,
            params,
            return_type,
        })
    }

    fn prelude_input_type(&mut self, args: &[Expr], name: &str) -> Option<Type> {
        prelude_input_arg(args, name).and_then(|arg| self.shallow_expr_type(arg))
    }

    fn record_prelude_call_effects(
        &mut self,
        segments: &[String],
        callee: &Expr,
        argument_count: usize,
    ) {
        if let Some(origin) = prelude_effect_origin(
            segments,
            callee,
            argument_count,
            self.function.package_name.as_deref(),
        ) {
            for effect in &origin.effects {
                self.inferred_effects.push(EffectUse {
                    effect: effect.clone(),
                    node_id: callee.node_id,
                    span: callee.span.clone(),
                    kind: "direct_call",
                    symbol: origin.symbol.clone(),
                });
            }
        }
    }

    fn infer_and_check_prelude_arguments(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        resolved: &mut ResolvedPreludeCall,
    ) {
        for (index, arg) in args.iter().enumerate() {
            let task_handle = if index == 0 && resolved.name == HTTP2_JOIN_WITH_NETWORK_CLEANUP {
                // Infer the handle without a result-derived expectation, even
                // when the shallow query did not resolve the item type.
                let actual = self.infer_expr(arg, None);
                (resolved.params, resolved.return_type) = http2_join_signature(Some(&actual));
                Some(actual)
            } else {
                None
            };
            let Some(param_type) = resolved.params.get(index) else {
                self.infer_expr(arg, None);
                continue;
            };
            let expected = ExpectedType {
                ty: param_type.clone(),
                source: ExpectedTypeSource::Inferred,
                origin_node_id: callee.node_id,
                origin_span: Some(callee.span.clone()),
                declaration_span: None,
                origin_message: "Prelude helper parameter type inferred here.",
            };
            let actual = task_handle.unwrap_or_else(|| self.infer_expr(arg, Some(&expected)));
            self.check_prelude_argument_assignable(&resolved.name, index, arg, &expected, &actual);
        }
    }
}
