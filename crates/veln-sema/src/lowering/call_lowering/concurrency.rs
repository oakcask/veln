use super::*;

impl CoreLowerer<'_> {
    pub(in crate::lowering) fn lower_name_concurrency_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&CoreType>,
    ) -> Option<CoreExpr> {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return None;
        };
        if !is_concurrency_call(segments) {
            return None;
        }
        let handle_type = args.first().and_then(|arg| self.shallow_expr_type(arg));
        let second = args.get(1).and_then(|arg| self.shallow_expr_type(arg));
        let evidence =
            crate::effects::receive_evidence(segments, handle_type.as_ref(), second.as_ref());
        let signature = core_concurrency_signature(segments, expected, evidence, None, None);
        Some(self.lower_concurrency_call_with_signature(expr, segments, args, signature))
    }

    pub(in crate::lowering) fn lower_type_applied_concurrency_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&CoreType>,
    ) -> Option<CoreExpr> {
        if let Some((segments, type_args)) = callee.callee_name_path_and_type_args()
            && is_concurrency_call(segments)
            && matches!(callee.kind, ExprKind::TypeApply { .. })
        {
            let type_args = type_args.unwrap_or(&[]);
            self.validate_concurrency_type_arity(callee, segments, type_args);
            let explicit_item = type_args
                .first()
                .and_then(|type_arg| parse_type_annotation(type_arg).ok())
                .map(|ty| self.parsed_core_type(ty));
            let explicit_context = type_args
                .get(1)
                .filter(|_| matches!(segments, [module, name] if module == "task" && name == "spawn_with"))
                .and_then(|type_arg| parse_type_annotation(type_arg).ok())
                .map(|ty| self.parsed_core_type(ty));
            let handle_type = args.first().and_then(|arg| self.shallow_expr_type(arg));
            let signature = core_concurrency_signature(
                segments,
                expected,
                handle_type.as_ref(),
                explicit_item.as_ref(),
                explicit_context.as_ref(),
            );
            return Some(
                self.lower_concurrency_call_with_signature(expr, segments, args, signature),
            );
        }
        None
    }

    pub(in crate::lowering) fn lower_concurrency_call_with_signature(
        &mut self,
        expr: &Expr,
        segments: &[String],
        args: &[Expr],
        signature: Option<(Vec<CoreType>, CoreType)>,
    ) -> CoreExpr {
        if let Some((params, _)) = &signature {
            self.validate_call_arity(expr, args.len(), params.len(), false);
        }
        let lowered_args = self.lower_args_with_params(
            args,
            signature.as_ref().map(|(params, _)| params.as_slice()),
        );
        let name = segments.join("::");
        let target = self.callback_boundary_target(
            CoreCallbackTarget::ConcurrencyBuiltin(name),
            &lowered_args,
            expr,
        );
        self.core_expr(
            expr,
            signature
                .map(|(_, return_type)| return_type)
                .unwrap_or(CoreType::Unknown),
            CoreExprKind::Call {
                target,
                args: lowered_args,
            },
        )
    }

    fn validate_concurrency_type_arity(
        &mut self,
        callee: &Expr,
        segments: &[String],
        type_args: &[String],
    ) {
        if let Some(expected) = expected_concurrency_type_arg_count(segments)
            && type_args.len() > expected
        {
            self.unsupported_expression(
                callee,
                "type_argument_count_mismatch",
                format!(
                    "`{}` expects at most {expected} type argument(s), found {}",
                    segments.join("::"),
                    type_args.len()
                ),
                Some(JsonValue::object([
                    (
                        "expected_type_argument_count",
                        JsonValue::Number(expected as i64),
                    ),
                    (
                        "actual_type_argument_count",
                        JsonValue::Number(type_args.len() as i64),
                    ),
                ])),
            );
        }
    }
}
