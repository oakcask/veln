use super::*;

impl<'a> FunctionChecker<'a> {
    pub(in crate::analysis::body) fn infer_try(
        &mut self,
        expr: &Expr,
        inner: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        let (mut inner_expected, mut value_type, error_type) =
            self.try_inner_expected(expr, expected);
        let diagnostic_count = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let actual = self.infer_expr(inner, Some(&inner_expected));
        if expected.is_none()
            && let Some((actual_value, _)) = adt::propagation_result_parts(&actual)
        {
            inner_expected.ty = adt::result_type(actual_value.clone(), error_type);
        }
        self.check_assignable(
            inner,
            &inner_expected.ty,
            &actual,
            &inner_expected,
            "return_value",
        );
        let actual_success = adt::propagation_result_parts(&actual).map(|(value, _)| value);
        if let Some(value) = actual_success {
            if self.diagnostics.len() == diagnostic_count
                && self.rejected_call_applications == rejected_before
                && crate::semantic_model::type_is_ground(value)
            {
                // The expectation checks the operand; it does not replace its
                // admitted success type (for example, a nominal refinement).
                value_type = value.clone();
            } else {
                adt::merge_type_holes(&mut value_type, value);
            }
        }
        // A propagation failure does not erase the independently established
        // success type, or turn a contextual recovery type into evidence.
        self.divisor_admission.operand_types.project_result_success(
            expr.node_id,
            inner.node_id,
            &actual,
            &value_type,
        );
        value_type
    }

    fn try_inner_expected(
        &self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> (ExpectedType, Type, Type) {
        let return_result = self
            .function
            .return_type
            .as_deref()
            .and_then(|return_type| parse_type_annotation(return_type).ok())
            .map(|ty| self.canonicalize_annotation(ty))
            .and_then(|return_type| {
                adt::propagation_result_parts(&return_type)
                    .map(|(value, error)| (value.clone(), error.clone()))
            });
        let (value_type, error_type) = match (expected, return_result) {
            (Some(expected), Some((_, error_type))) => (expected.ty.clone(), error_type),
            (Some(expected), None) => (expected.ty.clone(), Type::Unknown),
            (None, Some((_, error_type))) => (Type::Unknown, error_type),
            (None, None) => (Type::Unknown, Type::Unknown),
        };
        let inner_expected = ExpectedType {
            ty: adt::result_type(value_type.clone(), error_type.clone()),
            source: ExpectedTypeSource::Inferred,
            origin_node_id: expected.map_or(expr.node_id, |expected| expected.origin_node_id),
            origin_span: expected.and_then(|expected| expected.origin_span.clone()),
            declaration_span: None,
            origin_message: expected.map_or(
                "Result propagation expected type inferred here.",
                |expected| expected.origin_message,
            ),
        };
        (inner_expected, value_type, error_type)
    }

    pub(in crate::analysis::body) fn infer_prefix(
        &mut self,
        node_id: NodeId,
        op: veln_ast::PrefixOp,
        expr: &Expr,
        expected_result: Option<&ExpectedType>,
    ) -> Type {
        let operand_type = match op {
            veln_ast::PrefixOp::Not => Type::bool(),
            veln_ast::PrefixOp::Negate => {
                let Some(ty) = self.numeric_operand_type(expected_result, &[expr]) else {
                    let (ty, is_int) = self.infer_uncontextualized_numeric_operands(&[expr]);
                    self.record_int_type_evidence(node_id, &ty, is_int);
                    self.retain_float_operator(node_id, &ty);
                    return ty;
                };
                ty
            }
            veln_ast::PrefixOp::BitwiseNot => Type::int(),
        };
        if operand_type == Type::float()
            && let Some(name) = float_prefix_prelude_name(op)
        {
            self.retain_float_operator(node_id, &operand_type);
            return self.infer_builtin_unary_call(name, expr);
        }
        let expected = ExpectedType {
            ty: operand_type,
            source: ExpectedTypeSource::Inferred,
            origin_node_id: expr.node_id,
            origin_span: Some(expr.span.clone()),
            declaration_span: None,
            origin_message: "Operator operand type inferred here.",
        };
        let actual = self.infer_expr(expr, Some(&expected));
        let resolved = if op == veln_ast::PrefixOp::Not {
            self.is_resolved_bool(expr, &actual)
        } else {
            self.is_resolved_int(expr, &actual)
        };
        self.record_int_type_evidence(node_id, &expected.ty, resolved);
        self.check_assignable(expr, &expected.ty, &actual, &expected, "operator_operand");
        expected.ty
    }

    pub(in crate::analysis::body) fn infer_binary(
        &mut self,
        node_id: NodeId,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        expected_result: Option<&ExpectedType>,
    ) -> Type {
        if op == BinaryOp::PipeGreater {
            return self.infer_pipeline(node_id, left, right, expected_result);
        }

        if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            return self.infer_equality(node_id, left, right);
        }

        self.report_initializer_literal_zero_remainder(op, left, right);
        self.report_invalid_literal_shift_count(op, right);

        let numeric_type = self.binary_numeric_operand_type(op, left, right, expected_result);
        let numeric_type = match numeric_type {
            Some(ty) => ty,
            None if is_ordering_op(op) || float_arithmetic_prelude_name(op).is_some() => {
                let (ty, both_int) = self.infer_uncontextualized_numeric_operands(&[left, right]);
                let result = binary_operator_types(op, ty.clone()).1;
                self.record_int_type_evidence(node_id, &result, both_int);
                if both_int {
                    self.check_constant_divisor(node_id, op, left, right);
                }
                self.retain_float_operator(node_id, &ty);
                return result;
            }
            None => Type::int(),
        };
        if numeric_type == Type::float()
            && let Some(name) =
                float_comparison_prelude_name(op).or_else(|| float_arithmetic_prelude_name(op))
        {
            self.retain_float_operator(node_id, &numeric_type);
            return self.infer_builtin_binary_call(name, left, right);
        }
        self.check_binary_operands(node_id, op, left, right, numeric_type)
    }

    fn check_binary_operands(
        &mut self,
        node_id: NodeId,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        numeric_type: Type,
    ) -> Type {
        let (operand_type, result_type) = binary_operator_types(op, numeric_type);
        let expected = ExpectedType {
            ty: operand_type,
            source: ExpectedTypeSource::Inferred,
            origin_node_id: left.node_id,
            origin_span: Some(left.span.clone()),
            declaration_span: None,
            origin_message: "Operator operand type inferred here.",
        };
        let actual_left = self.infer_expr(left, Some(&expected));
        self.check_assignable(
            left,
            &expected.ty,
            &actual_left,
            &expected,
            "operator_operand",
        );
        let actual_right = self.infer_expr(right, Some(&expected));
        self.check_assignable(
            right,
            &expected.ty,
            &actual_right,
            &expected,
            "operator_operand",
        );
        let both_int =
            self.is_resolved_int(left, &actual_left) && self.is_resolved_int(right, &actual_right);
        let result_established = if matches!(op, BinaryOp::And | BinaryOp::Or) {
            self.is_resolved_bool(left, &actual_left) && self.is_resolved_bool(right, &actual_right)
        } else {
            both_int
        };
        self.record_int_type_evidence(node_id, &result_type, result_established);
        if both_int {
            self.check_constant_divisor(node_id, op, left, right);
        }
        result_type
    }

    fn infer_equality(&mut self, node_id: NodeId, left: &Expr, right: &Expr) -> Type {
        let constructor_context = self
            .equality_constructor_context(left, right)
            .or_else(|| self.equality_constructor_context(right, left));
        let diagnostics_before = self.diagnostics.len();
        let rejected_before = self.rejected_call_applications;
        let mut infer = |operand: &Expr, peer: &Expr| {
            let expected = constructor_context
                .as_ref()
                .filter(|(node, _)| *node == operand.node_id)
                .map(|(_, ty)| ExpectedType {
                    ty: ty.as_type().clone(),
                    source: ExpectedTypeSource::Inferred,
                    origin_node_id: peer.node_id,
                    origin_span: Some(peer.span.clone()),
                    declaration_span: None,
                    origin_message: "Other equality operand is here.",
                });
            self.infer_expr(operand, expected.as_ref())
        };
        let left_type = infer(left, right);
        let right_type = infer(right, left);
        if self.diagnostics.len() == diagnostics_before
            && self.rejected_call_applications == rejected_before
        {
            self.check_equality_operands((left, &left_type), (right, &right_type));
        }
        let established = self.diagnostics.len() == diagnostics_before
            && self.rejected_call_applications == rejected_before;
        if established && let Some((node_id, context)) = constructor_context {
            let previous = self
                .checked_call_types
                .equality_operands
                .insert(node_id, context);
            if !self.binding_inference_transactions.is_empty() {
                self.binding_inference_changes
                    .push(BindingInferenceChange::EqualityOperand { node_id, previous });
            }
        }
        let result = Type::bool();
        self.record_int_type_evidence(node_id, &result, established);
        result
    }

    fn check_equality_operands(&mut self, left: (&Expr, &Type), right: (&Expr, &Type)) {
        let mut function_operand = false;
        for (operand, ty) in [left, right] {
            if matches!(ty, Type::Function { .. }) {
                function_operand = true;
                self.report_equality_function_operand(operand);
            }
        }
        if !function_operand
            && !crate::type_relations::equality_operands_compatible(
                left.1,
                right.1,
                &self.environment.adts,
            )
        {
            self.report_incompatible_equality_operand(right.0, right.1, left.0, left.1);
        }
    }

    fn retain_float_operator(&mut self, node_id: NodeId, ty: &Type) {
        if ty == &Type::float()
            && self.checked_call_types.float_operators.insert(node_id)
            && !self.binding_inference_transactions.is_empty()
        {
            self.binding_inference_changes
                .push(BindingInferenceChange::FloatOperator(node_id));
        }
    }

    // A known peer supplies context only to an owner-matched nullary
    // constructor, not to arbitrary heterogeneous equality operands.
    fn equality_constructor_context(
        &self,
        operand: &Expr,
        peer: &Expr,
    ) -> Option<(NodeId, crate::semantic_model::GroundType)> {
        let ExprKind::NamePath { segments, .. } = &operand.kind else {
            return None;
        };
        if self.shallow_expr_type(operand).is_some() {
            return None;
        }
        let context =
            crate::semantic_model::GroundType::try_from(self.shallow_expr_type(peer)?).ok()?;
        let descriptor = self.environment.adts.descriptor_for_type_prefer_module(
            context.as_type(),
            self.function.module_name.as_deref(),
        )?;
        self.environment
            .adts
            .constructor_for_descriptor(
                segments,
                descriptor,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
            )
            .filter(|constructor| constructor.variant.payload_fields.is_empty())?;
        // A peer's selected variant supplies ordinary payload arguments, not
        // a requirement that the compared constructor has that same variant.
        let context = match context.into_type() {
            Type::VariantRefinement {
                name,
                identity,
                args,
                ..
            } => Type::Named {
                name,
                identity,
                args,
            },
            ty => ty,
        };
        Some((
            operand.node_id,
            crate::semantic_model::GroundType::try_from(context).ok()?,
        ))
    }

    fn binary_numeric_operand_type(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        expected_result: Option<&ExpectedType>,
    ) -> Option<Type> {
        if op == BinaryOp::Remainder {
            Some(Type::int())
        } else if is_ordering_op(op) {
            self.numeric_operand_type(None, &[left, right])
        } else {
            self.numeric_operand_type(expected_result, &[left, right])
        }
    }

    fn infer_uncontextualized_numeric_operands(&mut self, operands: &[&Expr]) -> (Type, bool) {
        let actuals = operands
            .iter()
            .map(|expr| self.infer_expr(expr, None))
            .collect::<Vec<_>>();
        let ty = if actuals.iter().any(|ty| *ty == Type::float()) {
            Type::float()
        } else {
            Type::int()
        };
        let mut all_int = true;
        for (expr, actual) in operands.iter().zip(actuals) {
            let expected = ExpectedType {
                ty: ty.clone(),
                source: ExpectedTypeSource::Inferred,
                origin_node_id: expr.node_id,
                origin_span: Some(expr.span.clone()),
                declaration_span: None,
                origin_message: "Operator operand type inferred here.",
            };
            // Checking without context must not lose the existing completion
            // of an omitted monomorphic local by a later numeric use. Apply
            // the chosen operand constraint without rechecking calls or bodies.
            let actual = if let ExprKind::NamePath { segments, .. } = &expr.kind
                && let [name] = segments.as_slice()
            {
                self.infer_local_binding_name(name, expr, Some(&expected))
                    .unwrap_or(actual)
            } else {
                actual
            };
            self.check_assignable(expr, &ty, &actual, &expected, "operator_operand");
            all_int &= self.is_resolved_int(expr, &actual);
        }
        (ty, all_int)
    }

    fn infer_pipeline(
        &mut self,
        node_id: NodeId,
        left: &Expr,
        right: &Expr,
        expected_result: Option<&ExpectedType>,
    ) -> Type {
        let ExprKind::Call { callee, args } = &right.kind else {
            self.infer_expr(left, None);
            self.infer_expr(right, None);
            self.push_pipeline_target_diagnostic(
                right,
                "pipeline target is not a call",
                "call",
                "expression",
            );
            return Type::Unknown;
        };
        if !matches!(callee.kind, ExprKind::NamePath { .. }) {
            self.infer_expr(left, None);
            self.infer_expr(right, expected_result);
            self.push_pipeline_target_diagnostic(
                right,
                "pipeline target is not a named call",
                "named_call",
                "call",
            );
            return Type::Unknown;
        }

        let mut piped_args = Vec::with_capacity(args.len() + 1);
        piped_args.push(left.clone());
        piped_args.extend(args.iter().cloned());
        // The right-hand call is checked with the injected operand, without
        // passing through the ordinary expression observer.
        #[cfg(feature = "typing-oracle")]
        let previous = self
            .observations
            .as_mut()
            .and_then(|body| body.current_call.replace(right.node_id));
        let ty = self.infer_call(right, callee, &piped_args, expected_result);
        #[cfg(feature = "typing-oracle")]
        if let Some(body) = self.observations.as_mut() {
            body.current_call = previous;
        }
        self.divisor_admission
            .operand_types
            .forward_selected_result(node_id, Some(right.node_id));
        ty
    }

    fn push_pipeline_target_diagnostic(
        &mut self,
        right: &Expr,
        message: &str,
        expected: &str,
        actual: &str,
    ) {
        self.diagnostics.push(Diagnostic::new(
            "type.pipeline_target",
            Severity::Error,
            DiagnosticKind::Type,
            message,
            Some(right.span.clone()),
            JsonValue::object([
                ("phase", JsonValue::string("type")),
                ("node_id", JsonValue::string(right.node_id.display("expr"))),
                ("expected", JsonValue::string(expected)),
                ("actual", JsonValue::string(actual)),
                ("constraint", JsonValue::string("pipeline_target")),
            ]),
        ));
    }

    pub(in crate::analysis::body) fn infer_builtin_unary_call(
        &mut self,
        name: &str,
        arg: &Expr,
    ) -> Type {
        let Some((params, return_type)) = prelude_signature(name, None) else {
            return Type::Unknown;
        };
        let Some(param_type) = params.first() else {
            return return_type;
        };
        let expected = ExpectedType {
            ty: param_type.clone(),
            source: ExpectedTypeSource::Inferred,
            origin_node_id: arg.node_id,
            origin_span: Some(arg.span.clone()),
            declaration_span: None,
            origin_message: "Builtin operator parameter type inferred here.",
        };
        let context = crate::operator_rules::operand_expected_type(arg, Some(&expected.ty))
            .map(|_| &expected);
        let actual = self.infer_expr(arg, context);
        self.check_assignable(arg, &expected.ty, &actual, &expected, "operator_operand");
        return_type
    }

    pub(in crate::analysis::body) fn infer_builtin_binary_call(
        &mut self,
        name: &str,
        left: &Expr,
        right: &Expr,
    ) -> Type {
        let Some((params, return_type)) = prelude_signature(name, None) else {
            return Type::Unknown;
        };
        for (arg, param_type) in [left, right].into_iter().zip(params) {
            let expected = ExpectedType {
                ty: param_type,
                source: ExpectedTypeSource::Inferred,
                origin_node_id: arg.node_id,
                origin_span: Some(arg.span.clone()),
                declaration_span: None,
                origin_message: "Builtin operator parameter type inferred here.",
            };
            let context = crate::operator_rules::operand_expected_type(arg, Some(&expected.ty))
                .map(|_| &expected);
            let actual = self.infer_expr(arg, context);
            self.check_assignable(arg, &expected.ty, &actual, &expected, "operator_operand");
        }
        return_type
    }

    pub(in crate::analysis::body) fn check_prelude_argument_assignable(
        &mut self,
        helper_name: &str,
        arg_index: usize,
        arg: &Expr,
        expected: &ExpectedType,
        actual: &Type,
    ) {
        let diagnostic_count = self.diagnostics.len();
        self.check_assignable(arg, &expected.ty, actual, expected, "call_argument");
        let Some(diagnostic) = self.diagnostics.get_mut(diagnostic_count) else {
            return;
        };
        if helper_name == "vec_map"
            && arg_index == 1
            && function_returns_result(&expected.ty).is_none()
            && function_returns_result(actual).is_some()
        {
            diagnostic.related.push(JsonValue::object([
                ("kind", JsonValue::string("repair_hint")),
                (
                    "message",
                    JsonValue::string("Use `vec_try_map` when the callback returns `Result`."),
                ),
                ("span", span_json(&arg.span)),
            ]));
        }
    }
}

fn binary_operator_types(op: BinaryOp, numeric_type: Type) -> (Type, Type) {
    match op {
        BinaryOp::Or | BinaryOp::And => (Type::bool(), Type::bool()),
        BinaryOp::BitwiseOr
        | BinaryOp::BitwiseXor
        | BinaryOp::BitwiseAnd
        | BinaryOp::ShiftLeft
        | BinaryOp::ShiftRight
        | BinaryOp::ShiftRightLogical => (Type::int(), Type::int()),
        BinaryOp::Equal | BinaryOp::NotEqual => (Type::Unknown, Type::bool()),
        BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
            (numeric_type, Type::bool())
        }
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide => {
            (numeric_type.clone(), numeric_type)
        }
        BinaryOp::Remainder => (Type::int(), Type::int()),
        BinaryOp::PipeGreater => unreachable!("pipeline handled before binary operators"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use veln_ast::{BodyLineKind, lower_surface_ast};
    use veln_source::SourceFile;
    use veln_syntax::parse;

    #[test]
    fn contextual_propagation_keeps_the_admitted_success_payload() {
        let source = SourceFile::new(
            "main.veln",
            "type State\n\tReady\n\tClosed\nend\n\n\
             fn input() -> Result<State::Ready, String>\n\tOk(Ready)\nend\n\n\
             fn sample() -> Result<State, String>\n\tlet chosen: State = input()?\n\tOk(chosen)\nend\n",
        );
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        let environment = TypeEnvironment::from_module(&module);
        let sample = module
            .functions
            .iter()
            .find(|function| function.name.as_deref() == Some("sample"))
            .expect("sample function");
        let BodyLineKind::Let { expr, .. } = &sample.body[0].kind else {
            panic!("sample should contain the propagation expression");
        };
        let mut interner = VariantDiagnosticInterner::default();
        let mut checker =
            FunctionChecker::for_source_declaration(sample, &environment, &mut interner);
        let base = checker.canonicalize_annotation(parse_type_annotation("State").unwrap());
        let success =
            checker.canonicalize_annotation(parse_type_annotation("State::Ready").unwrap());
        let expected = ExpectedType {
            ty: base,
            source: ExpectedTypeSource::LocalAnnotation,
            origin_node_id: expr.node_id,
            origin_span: None,
            declaration_span: None,
            origin_message: "Consumer accepts the base.",
        };
        let result = checker.infer_expr(expr, Some(&expected));
        assert!(checker.diagnostics.is_empty(), "{:#?}", checker.diagnostics);
        assert_eq!(result, success);
    }
}
