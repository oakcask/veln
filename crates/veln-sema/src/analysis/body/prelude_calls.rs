use super::*;
use crate::effects::{
    HTTP2_JOIN_ARITY, http2_join_signature, prelude_effect_origin, runtime_task_item,
};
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
        let resolved = self.resolve_prelude_call(segments, args, expected)?;
        if resolved.name == HTTP2_JOIN_WITH_NETWORK_CLEANUP {
            let outer = std::mem::replace(&mut self.in_http2_join_arguments, true);
            let ty = self.infer_http2_join_call(expr, callee, segments, args);
            self.in_http2_join_arguments = outer;
            return Some(ty);
        }
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = &mut self.observations {
            body.prelude_helpers
                .insert(callee.node_id, resolved.name.clone());
        }

        self.record_prelude_call_effects(segments, callee, args.len());
        self.infer_and_check_prelude_arguments(callee, args, &resolved);
        Some(resolved.return_type)
    }

    fn infer_http2_join_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        segments: &[String],
        args: &[Expr],
    ) -> Type {
        let [worker, _, _] = args else {
            self.diagnostics
                .push(http2_join_arity_diagnostic(expr, args.len()));
            // Analyze evaluation effects without supplying parameter context
            // or retaining operand completions from the rejected call.
            self.infer_independent_rejected_arguments(args);
            self.rejected_call_applications += 1;
            return Type::Unknown;
        };
        let checked_before = std::mem::take(&mut self.checked_call_types);
        self.begin_binding_inference_transaction();
        let diagnostics_before = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let divisor_before = self.divisor_refusals.evaluations;
        let annotations_before = self.begin_annotation_query();

        let (params, actuals, result) = self.infer_http2_join_operands(callee, args, worker);
        let annotations_accepted = self.end_annotation_query(annotations_before);
        let divisor_refused = self.divisor_refusals.evaluations != divisor_before;
        let admitted = crate::types::admission::admit(
            true,
            diagnostics_before == self.diagnostics.len()
                && rejected_before == self.rejected_call_applications
                && annotations_accepted
                && !divisor_refused
                && runtime_task_item(&actuals[0]).is_some()
                && actuals.iter().all(|ty| !ty.contains_unknown()),
            params.iter().zip(&actuals),
            &Default::default(),
            &self.environment.adts,
        )
        .is_some();
        self.finish_call_argument_transaction(checked_before, admitted);
        if admitted {
            self.record_prelude_call_effects(segments, callee, args.len());
        } else if divisor_refused {
            self.retain_call_divisor_refusal(expr);
        }
        result
    }

    fn infer_http2_join_operands(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        worker: &Expr,
    ) -> (Vec<Type>, Vec<Type>, Type) {
        let task = self.infer_http2_join_worker(worker);
        let (params, result) = http2_join_signature(Some(&task));
        let actuals = self.check_http2_join_arguments(callee, args, &params, task);
        (params, actuals, result)
    }

    fn infer_http2_join_worker(&mut self, worker: &Expr) -> Type {
        let diagnostics_before = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let task = self.infer_expr(worker, None);
        if !task.contains_unknown()
            && diagnostics_before == self.diagnostics.len()
            && rejected_before == self.rejected_call_applications
            && self
                .incomplete_http2_workers
                .get_or_insert_with(|| {
                    self.environment
                        .incomplete_http2_workers(self.function, &self.resolution_uses)
                })
                .contains(&worker.node_id)
        {
            self.diagnostics.push(incomplete_http2_argument(worker));
        }
        task
    }

    fn check_http2_join_arguments(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        params: &[Type],
        task: Type,
    ) -> Vec<Type> {
        let mut task = Some(task);
        let mut actuals = Vec::with_capacity(HTTP2_JOIN_ARITY);
        for (index, (arg, param)) in args.iter().zip(params).enumerate() {
            let expected = prelude_argument_expected(callee, param);
            let actual = task
                .take()
                .unwrap_or_else(|| self.infer_expr(arg, Some(&expected)));
            let assignable = is_assignable_with_registry(param, &actual, &self.environment.adts);
            let wrong_worker_identity = index == 0
                && assignable
                && actual != Type::Unknown
                && runtime_task_item(&actual).is_none();
            if wrong_worker_identity {
                if !self.expression_value_is_wholly_rejected(arg, param) {
                    self.push_http2_worker_mismatch(arg, param, &actual, &expected);
                }
            } else if !assignable {
                self.check_assignable(arg, param, &actual, &expected, "call_argument");
            }
            let (refused, divisor_refused) = self.lexical_argument_refusal(arg, param);
            if refused {
                self.rejected_call_applications += 1;
            }
            if divisor_refused {
                self.divisor_refusals.evaluations += 1;
            }
            if actual.contains_unknown() && assignable && !wrong_worker_identity && !refused {
                self.diagnostics.push(incomplete_http2_argument(arg));
            }
            actuals.push(actual);
        }
        actuals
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
        resolved: &ResolvedPreludeCall,
    ) {
        for (index, arg) in args.iter().enumerate() {
            let Some(param_type) = resolved.params.get(index) else {
                self.infer_expr(arg, None);
                continue;
            };
            let expected = prelude_argument_expected(callee, param_type);
            let actual = self.infer_expr(arg, Some(&expected));
            self.check_prelude_argument_assignable(&resolved.name, index, arg, &expected, &actual);
        }
    }
}

fn incomplete_http2_argument(arg: &Expr) -> Diagnostic {
    Diagnostic::new(
        "type.call_inference_incomplete",
        Severity::Error,
        DiagnosticKind::Type,
        "HTTP/2 join argument has an unresolved type",
        Some(arg.span.clone()),
        JsonValue::object([("phase", JsonValue::string("type_check"))]),
    )
}

fn prelude_argument_expected(callee: &Expr, param: &Type) -> ExpectedType {
    ExpectedType {
        ty: param.clone(),
        source: ExpectedTypeSource::Inferred,
        origin_node_id: callee.node_id,
        origin_span: Some(callee.span.clone()),
        declaration_span: None,
        origin_message: "Prelude helper parameter type inferred here.",
    }
}
