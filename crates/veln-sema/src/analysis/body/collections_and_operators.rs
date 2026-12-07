use super::*;

mod operator_diagnostics;

impl<'a> FunctionChecker<'a> {
    pub(super) fn infer_record(
        &mut self,
        expr: &Expr,
        fields: &[RecordField],
        expected: Option<&ExpectedType>,
    ) -> Type {
        if let Some(empty_dict_type) = self.infer_empty_record_as_dict(expr, fields, expected) {
            return empty_dict_type;
        }
        let mut actual_fields = Vec::new();
        let mut seen_fields = BTreeMap::<String, (String, SourceSpan)>::new();
        for field in fields {
            self.check_duplicate_record_field(field, &mut seen_fields);
            actual_fields.push((field.name.clone(), self.infer_record_field(field, expected)));
        }
        let actual = Type::Record(actual_fields);
        if let Some(expected) = expected
            && matches!(expected.ty, Type::Record(_))
            && !type_contains_unknown(&expected.ty)
        {
            expected.ty.clone()
        } else {
            actual
        }
    }

    fn infer_empty_record_as_dict(
        &mut self,
        expr: &Expr,
        fields: &[RecordField],
        expected: Option<&ExpectedType>,
    ) -> Option<Type> {
        let expected =
            expected.filter(|expected| fields.is_empty() && expected.ty.dict_parts().is_some())?;
        if type_contains_unknown(&expected.ty) {
            self.push_ambiguous_empty_collection_type(
                expr.node_id,
                expr.span.clone(),
                "Dict",
                &expected.ty,
            );
        }
        Some(expected.ty.clone())
    }

    fn check_duplicate_record_field(
        &mut self,
        field: &RecordField,
        seen_fields: &mut BTreeMap<String, (String, SourceSpan)>,
    ) {
        if let Some((first_node_id, first_span)) = seen_fields.get(&field.name) {
            self.diagnostics.push(duplicate_name_diagnostic(
                &field.name,
                "record_field",
                "record field",
                field.node_id.display("field"),
                field.span.clone(),
                first_node_id.clone(),
                first_span,
            ));
        } else {
            seen_fields.insert(
                field.name.clone(),
                (field.node_id.display("field"), field.span.clone()),
            );
        }
    }

    fn infer_record_field(&mut self, field: &RecordField, expected: Option<&ExpectedType>) -> Type {
        let field_expected = record_field_expected(field, expected);
        let actual = self.infer_expr(&field.expr, field_expected.as_ref());
        let aggregate_actual = field_expected.as_ref().map_or_else(
            || actual.clone(),
            |expected| {
                inferred_aggregate_member_type_with_expected(
                    actual.clone(),
                    &expected.ty,
                    &self.environment.adts,
                )
            },
        );
        if let Some(field_expected) = &field_expected {
            if matches!(
                field_expected.source,
                ExpectedTypeSource::SchemaEncodeParameter
            ) {
                self.check_schema_encode_assignable(
                    &field.expr,
                    &field_expected.ty,
                    &aggregate_actual,
                    field_expected,
                    "record_field",
                );
            } else {
                self.check_assignable_nested(
                    &field.expr,
                    &field_expected.ty,
                    &aggregate_actual,
                    field_expected,
                    "record_field",
                );
            }
        }
        aggregate_actual
    }

    pub(super) fn infer_dict(
        &mut self,
        expr: &Expr,
        entries: &[DictEntry],
        expected: Option<&ExpectedType>,
    ) -> Type {
        let diagnostic_count = self.diagnostics.len();
        self.check_ambiguous_empty_dict(expr, entries, expected);
        let (expected_key, expected_value) = expected
            .and_then(|expected| expected.ty.dict_parts())
            .map_or((Type::Unknown, Type::Unknown), |(key, value)| {
                (key.clone(), value.clone())
            });
        let contextual_key = expected_key != Type::Unknown;
        let contextual_value = expected_value != Type::Unknown;
        let mut key_type = expected_key.clone();
        let mut value_type = expected_value.clone();
        let mut joined_keys = None;
        let mut joined_values = None;
        for entry in entries {
            key_type = self.infer_dict_member(
                &entry.key,
                &key_type,
                &mut joined_keys,
                &expected_key,
                contextual_key,
                expected,
                expr,
                "Dict key type inferred here.",
                "dict_key",
            );
            value_type = self.infer_dict_member(
                &entry.value,
                &value_type,
                &mut joined_values,
                &expected_value,
                contextual_value,
                expected,
                expr,
                "Dict value type inferred here.",
                "dict_value",
            );
        }
        if let Some(joined) = joined_keys {
            let Some(resolved) = joined.resolved_result_type() else {
                return Type::Unknown;
            };
            key_type = resolved;
        }
        if let Some(joined) = joined_values {
            let Some(resolved) = joined.resolved_result_type() else {
                return Type::Unknown;
            };
            value_type = resolved;
        }
        self.materialize_dict_type(
            key_type,
            value_type,
            expected,
            self.diagnostics.len() != diagnostic_count,
        )
    }

    fn check_ambiguous_empty_dict(
        &mut self,
        expr: &Expr,
        entries: &[DictEntry],
        expected: Option<&ExpectedType>,
    ) {
        if let Some(expected) = expected
            && entries.is_empty()
            && expected.ty.dict_parts().is_some()
            && type_contains_unknown(&expected.ty)
        {
            self.push_ambiguous_empty_collection_type(
                expr.node_id,
                expr.span.clone(),
                "Dict",
                &expected.ty,
            );
        }
    }

    fn materialize_dict_type(
        &self,
        key_type: Type,
        value_type: Type,
        expected: Option<&ExpectedType>,
        diagnostics_changed: bool,
    ) -> Type {
        let actual = Type::dict(key_type, value_type);
        expected
            .filter(|expected| {
                expected.ty.dict_parts().is_some()
                    && !type_contains_unknown(&expected.ty)
                    && (diagnostics_changed || !type_contains_variant_refinement(&actual))
            })
            .map_or(actual, |expected| expected.ty.clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn infer_dict_member(
        &mut self,
        item: &Expr,
        current_type: &Type,
        joined_type: &mut Option<AggregateTypeJoin>,
        contextual_type: &Type,
        has_contextual_type: bool,
        expected: Option<&ExpectedType>,
        dict_expr: &Expr,
        origin_message: &'static str,
        constraint: &'static str,
    ) -> Type {
        let item_expected = self.dict_member_expected(
            item,
            current_type,
            joined_type.as_ref(),
            contextual_type,
            expected,
            dict_expr,
            origin_message,
        );
        let item_diagnostic_count = self.diagnostics.len();
        self.begin_binding_inference_transaction();
        let actual = self.infer_expr(item, Some(&item_expected));
        if self.diagnostics.len() != item_diagnostic_count {
            self.rollback_binding_inference_transaction();
            return current_type.clone();
        }
        let aggregate = dict_member_aggregate_type(
            &actual,
            contextual_type,
            has_contextual_type,
            &self.environment.adts,
        );
        let joined =
            self.join_dict_member(current_type, joined_type, &aggregate, has_contextual_type);
        self.check_dict_member(
            item,
            &item_expected,
            &actual,
            &aggregate,
            joined_type.as_ref(),
            has_contextual_type,
            joined,
            constraint,
        );
        if self.diagnostics.len() != item_diagnostic_count {
            self.rollback_binding_inference_transaction();
            return current_type.clone();
        }
        self.commit_binding_inference_transaction();
        if current_type == &Type::Unknown {
            if !has_contextual_type {
                *joined_type = AggregateTypeJoin::new(&self.environment.adts, &aggregate);
            }
            aggregate
        } else {
            current_type.clone()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn dict_member_expected(
        &self,
        item: &Expr,
        current_type: &Type,
        joined_type: Option<&AggregateTypeJoin>,
        contextual_type: &Type,
        expected: Option<&ExpectedType>,
        dict_expr: &Expr,
        origin_message: &'static str,
    ) -> ExpectedType {
        let item_type = if contextual_type != &Type::Unknown {
            contextual_type.clone()
        } else if let Some(joined) = joined_type {
            joined.expression_admitted_context(
                item,
                &self.environment.adts,
                self.function.module_name.as_deref(),
                &self.resolution_uses,
                &|name| self.projection_local_context(name),
            )
        } else if type_contains_unknown(current_type) {
            Type::Unknown
        } else {
            current_type.clone()
        };
        let admitted = contextual_type == &Type::Unknown
            && joined_type.is_some()
            && item_type != Type::Unknown;
        let mut expected = collection_item_expected(
            item_type,
            expected,
            dict_expr.node_id,
            dict_expr.span.clone(),
            origin_message,
        );
        if admitted {
            expected.source = ExpectedTypeSource::AdmittedAggregate;
            expected.declaration_span = None;
        }
        expected
    }

    fn join_dict_member(
        &self,
        current_type: &Type,
        joined_type: &mut Option<AggregateTypeJoin>,
        aggregate: &Type,
        has_contextual_type: bool,
    ) -> bool {
        if has_contextual_type {
            return false;
        }
        if joined_type.is_none() && current_type != &Type::Unknown {
            *joined_type = AggregateTypeJoin::new(&self.environment.adts, current_type);
        }
        joined_type
            .as_mut()
            .is_some_and(|joined| joined.try_join(&self.environment.adts, aggregate))
    }

    #[allow(clippy::too_many_arguments)]
    fn check_dict_member(
        &mut self,
        item: &Expr,
        item_expected: &ExpectedType,
        actual: &Type,
        aggregate: &Type,
        joined_type: Option<&AggregateTypeJoin>,
        has_contextual_type: bool,
        joined: bool,
        constraint: &'static str,
    ) {
        if (!has_contextual_type && joined)
            || (joined_type.is_none()
                && is_assignable_nested_with_registry(
                    &item_expected.ty,
                    aggregate,
                    &self.environment.adts,
                ))
            || (has_contextual_type
                && is_assignable_nested_with_registry(
                    &item_expected.ty,
                    aggregate,
                    &self.environment.adts,
                ))
        {
            return;
        }
        let mismatch_expected = joined_type
            .map(AggregateTypeJoin::result_type)
            .unwrap_or_else(|| item_expected.ty.clone());
        let mismatch_context = ExpectedType {
            ty: mismatch_expected,
            ..item_expected.clone()
        };
        if !has_contextual_type && joined_type.is_some() {
            self.push_inferred_type_mismatch(
                item,
                &mismatch_context.ty,
                actual,
                &mismatch_context,
                constraint,
            );
        } else {
            self.check_contextual_assignable_nested(
                item,
                &mismatch_context.ty,
                actual,
                &mismatch_context,
                constraint,
            );
        }
    }

    pub(super) fn infer_try(
        &mut self,
        expr: &Expr,
        inner: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Type {
        let return_result = self
            .function
            .return_type
            .as_deref()
            .and_then(|return_type| parse_type_annotation(return_type).ok())
            .map(|ty| self.canonicalize_annotation(ty))
            .and_then(|return_type| {
                adt::result_parts(&return_type).map(|(value, error)| (value.clone(), error.clone()))
            });
        let (value_type, error_type) = match (expected, return_result) {
            (Some(expected), Some((_, error_type))) => (expected.ty.clone(), error_type),
            (Some(expected), None) => (expected.ty.clone(), Type::Unknown),
            (None, Some((_, error_type))) => (Type::Unknown, error_type),
            (None, None) => (Type::Unknown, Type::Unknown),
        };
        let mut inner_expected = ExpectedType {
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
        let actual = self.infer_expr(inner, Some(&inner_expected));
        if expected.is_none()
            && let Some((actual_value, _)) = adt::result_parts(&actual)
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
        expected.map_or_else(
            || {
                adt::result_parts(&actual)
                    .map(|(value, _)| value.clone())
                    .unwrap_or(Type::Unknown)
            },
            |_| value_type,
        )
    }

    pub(super) fn infer_prefix(
        &mut self,
        op: veln_ast::PrefixOp,
        expr: &Expr,
        expected_result: Option<&ExpectedType>,
    ) -> Type {
        let operand_type = match op {
            veln_ast::PrefixOp::Not => Type::bool(),
            veln_ast::PrefixOp::Negate => self.numeric_operand_type(expected_result, &[expr]),
            veln_ast::PrefixOp::BitwiseNot => Type::int(),
        };
        if operand_type == Type::float()
            && let Some(name) = float_prefix_prelude_name(op)
        {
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
        self.check_assignable(expr, &expected.ty, &actual, &expected, "operator_operand");
        expected.ty
    }

    pub(super) fn infer_binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        expected_result: Option<&ExpectedType>,
    ) -> Type {
        if op == BinaryOp::PipeGreater {
            return self.infer_pipeline(left, right, expected_result);
        }

        if op == BinaryOp::Remainder {
            self.report_literal_zero_remainder(left, right);
        }

        self.report_invalid_literal_shift_count(op, right);

        let numeric_type = if op == BinaryOp::Remainder {
            Type::int()
        } else if is_ordering_op(op) {
            self.numeric_operand_type(None, &[left, right])
        } else {
            self.numeric_operand_type(expected_result, &[left, right])
        };
        if numeric_type == Type::float() {
            if let Some(name) = float_comparison_prelude_name(op) {
                return self.infer_builtin_binary_call(name, left, right);
            }
            if let Some(name) = float_arithmetic_prelude_name(op) {
                return self.infer_builtin_binary_call(name, left, right);
            }
        }
        let (operand_type, result_type) = match op {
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
        };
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
        result_type
    }

    pub(super) fn infer_pipeline(
        &mut self,
        left: &Expr,
        right: &Expr,
        expected_result: Option<&ExpectedType>,
    ) -> Type {
        let ExprKind::Call { callee, args } = &right.kind else {
            self.infer_expr(left, None);
            self.infer_expr(right, None);
            self.diagnostics.push(Diagnostic::new(
                "type.pipeline_target",
                Severity::Error,
                DiagnosticKind::Type,
                "pipeline target is not a call",
                Some(right.span.clone()),
                JsonValue::object([
                    ("phase", JsonValue::string("type")),
                    ("node_id", JsonValue::string(right.node_id.display("expr"))),
                    ("expected", JsonValue::string("call")),
                    ("actual", JsonValue::string("expression")),
                    ("constraint", JsonValue::string("pipeline_target")),
                ]),
            ));
            return Type::Unknown;
        };
        if !matches!(callee.kind, ExprKind::NamePath { .. }) {
            self.infer_expr(left, None);
            self.infer_expr(right, expected_result);
            self.diagnostics.push(Diagnostic::new(
                "type.pipeline_target",
                Severity::Error,
                DiagnosticKind::Type,
                "pipeline target is not a named call",
                Some(right.span.clone()),
                JsonValue::object([
                    ("phase", JsonValue::string("type")),
                    ("node_id", JsonValue::string(right.node_id.display("expr"))),
                    ("expected", JsonValue::string("named_call")),
                    ("actual", JsonValue::string("call")),
                    ("constraint", JsonValue::string("pipeline_target")),
                ]),
            ));
            return Type::Unknown;
        }

        let mut piped_args = Vec::with_capacity(args.len() + 1);
        piped_args.push(left.clone());
        piped_args.extend(args.iter().cloned());
        self.infer_call(right, callee, &piped_args, expected_result)
    }

    pub(super) fn infer_builtin_unary_call(&mut self, name: &str, arg: &Expr) -> Type {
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
        let actual = self.infer_expr(arg, Some(&expected));
        self.check_numeric_operator_assignable(arg, &expected.ty, &actual, &expected);
        return_type
    }

    pub(super) fn infer_builtin_binary_call(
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
            let actual = self.infer_expr(arg, Some(&expected));
            self.check_numeric_operator_assignable(arg, &expected.ty, &actual, &expected);
        }
        return_type
    }

    pub(super) fn check_numeric_operator_assignable(
        &mut self,
        expr: &Expr,
        expected: &Type,
        actual: &Type,
        expected_context: &ExpectedType,
    ) {
        if expected == &Type::float() && actual == &Type::int() {
            return;
        }
        self.check_assignable(expr, expected, actual, expected_context, "operator_operand");
    }

    pub(super) fn check_prelude_argument_assignable(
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

    pub(super) fn numeric_operand_type(
        &self,
        expected_result: Option<&ExpectedType>,
        operands: &[&Expr],
    ) -> Type {
        if expected_result.is_some_and(|expected| expected.ty == Type::float()) {
            return Type::float();
        }
        if operands.iter().any(|expr| {
            self.shallow_expr_type(expr)
                .is_some_and(|ty| ty == Type::float())
        }) {
            return Type::float();
        }
        Type::int()
    }

    fn shallow_generic_function(&self, callee: &Expr) -> Option<&FunctionSignature> {
        if matches!(callee.callee_name_path(), Some([name]) if self.visible_binding_index(name).is_some())
        {
            return None;
        }
        let function = crate::call_resolution::generic::direct_function(
            callee,
            self.function,
            self.environment,
        )?;
        (!function.type_parameters.is_empty()
            && crate::call_resolution::generic::in_direct_scope(function, self.environment))
        .then_some(function)
    }

    pub(super) fn shallow_expr_type(&self, expr: &Expr) -> Option<Type> {
        self.shallow_expr_type_with_expected(expr, None)
    }

    fn shallow_expr_type_with_expected(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> Option<Type> {
        match &expr.kind {
            ExprKind::StringLiteral(_) => Some(Type::string()),
            ExprKind::IntLiteral(_) => Some(Type::int()),
            ExprKind::FloatLiteral { .. } => Some(Type::float()),
            ExprKind::BoolLiteral(_) => Some(Type::bool()),
            ExprKind::Unit => Some(Type::unit()),
            ExprKind::NamePath { segments, .. } => self.shallow_name_path_type(segments),
            ExprKind::Record(fields) => fields
                .iter()
                .map(|field| {
                    Some((
                        field.name.clone(),
                        self.shallow_expr_type_with_expected(
                            &field.expr,
                            expected.and_then(|ty| ty.record_field(&field.name)),
                        )?,
                    ))
                })
                .collect::<Option<Vec<_>>>()
                .map(Type::Record),
            ExprKind::Call { callee, args } if self.shallow_generic_function(callee).is_some() => {
                let function = self.shallow_generic_function(callee)?;
                (args.len() == function.params.len())
                    .then(|| {
                        crate::call_resolution::generic::infer_instance(
                            function,
                            expected,
                            &self.environment.adts,
                            |index, param| {
                                self.shallow_expr_type_with_expected(&args[index], Some(param))
                            },
                        )
                    })
                    .flatten()
                    .map(crate::call_resolution::generic::InstanceProgress::into_result_type)
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.shallow_expr_type(base)?.record_field(field).cloned()
            }
            ExprKind::Call { callee, args } => self
                .shallow_constructor_type(callee, args, expected)
                .or_else(|| {
                    self.call_signature(
                        callee,
                        expected,
                        crate::call_resolution::CallArgumentEvidence::default(),
                    )
                    .map(|(_, _, return_type, _)| return_type)
                }),
            ExprKind::List(items) => {
                let element = expected.and_then(Type::vec_part);
                if let Some(first) = items.first() {
                    self.shallow_expr_type_with_expected(first, element)
                        .map(Type::vec)
                } else {
                    Some(Type::vec(element.cloned().unwrap_or(Type::Unknown)))
                }
            }
            _ => None,
        }
    }

    fn shallow_constructor_type(
        &self,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&Type>,
    ) -> Option<Type> {
        let segments = callee.callee_name_path()?;
        if matches!(segments, [name] if self.visible_binding_index(name).is_some()) {
            return None;
        }
        let ConstructorLookup::Found(constructor) = self.environment.adts.constructor(
            segments,
            self.function.module_name.as_deref(),
            &self.resolution_uses,
        ) else {
            return None;
        };
        if args.len() != constructor.variant.payload_fields.len() {
            return None;
        }
        let mut constraints =
            crate::aggregate_type_join::ConstructorTypeArgConstraints::new(constructor);
        for (index, arg) in args.iter().enumerate() {
            let param = constraints.payload_expected(expected, constructor, index);
            let actual = self.shallow_expr_type_with_expected(arg, Some(&param))?;
            constraints
                .contribute_payload(
                    constructor,
                    index,
                    &actual,
                    expected,
                    &self.environment.adts,
                )
                .ok()?;
        }
        let arguments = constraints.finish(expected, constructor);
        Some(adt::refined_constructed_type_from_args(
            constructor,
            &arguments,
        ))
    }

    fn shallow_name_path_type(&self, segments: &[String]) -> Option<Type> {
        if let [name] = segments
            && let Some(index) = self.visible_binding_index(name)
        {
            return Some(self.binding_type(index));
        }
        if let crate::types::ModuleValueLookup::Available(value) =
            self.environment.module_value_path_in_owner(
                segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            )
        {
            return Some(value.ty.clone());
        }
        let function = match segments {
            [name] => self
                .environment
                .unqualified_function_in_owner(
                    name,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
                .found(),
            _ => self.environment.function_path_for_value_in_owner(
                segments,
                self.function.module_name.as_deref(),
                self.function.package_name.as_deref(),
            ),
        };
        function.map(|function| function.ty())
    }
}

fn dict_member_aggregate_type(
    actual: &Type,
    contextual_type: &Type,
    has_contextual_type: bool,
    adts: &crate::adt::registry::AdtRegistry,
) -> Type {
    if has_contextual_type {
        inferred_aggregate_member_type_with_expected(actual.clone(), contextual_type, adts)
    } else {
        actual.clone()
    }
}

fn record_field_expected(
    field: &RecordField,
    expected: Option<&ExpectedType>,
) -> Option<ExpectedType> {
    expected
        .and_then(|expected| expected.ty.record_field(&field.name))
        .cloned()
        .map(|ty| ExpectedType {
            ty,
            source: expected.map_or(ExpectedTypeSource::Unknown, |expected| expected.source),
            origin_node_id: expected.map_or(field.node_id, |expected| expected.origin_node_id),
            origin_span: expected.and_then(|expected| expected.origin_span.clone()),
            declaration_span: expected.and_then(|expected| expected.declaration_span.clone()),
            origin_message: expected.map_or("Expected type inferred here.", |expected| {
                expected.origin_message
            }),
        })
}
