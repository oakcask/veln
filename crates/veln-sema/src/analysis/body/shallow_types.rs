use super::*;

impl<'a> FunctionChecker<'a> {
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
            ExprKind::Record(fields) => self.shallow_record_type(fields, expected),
            ExprKind::Call { callee, args } => self.shallow_call_type(callee, args, expected),
            ExprKind::FieldAccess { base, field, .. } => {
                self.shallow_expr_type(base)?.record_field(field).cloned()
            }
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

    fn shallow_record_type(&self, fields: &[RecordField], expected: Option<&Type>) -> Option<Type> {
        fields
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
            .map(Type::Record)
    }

    fn shallow_call_type(
        &self,
        callee: &Expr,
        args: &[Expr],
        expected: Option<&Type>,
    ) -> Option<Type> {
        if let Some(function) = self.shallow_generic_function(callee) {
            if args.len() != function.params.len() {
                return None;
            }
            return crate::call_resolution::generic::infer_instance(
                function,
                expected,
                &self.environment.adts,
                |index, param| self.shallow_expr_type_with_expected(&args[index], Some(param)),
            )
            .map(crate::call_resolution::generic::InstanceProgress::into_result_type);
        }
        self.shallow_constructor_type(callee, args, expected)
            .or_else(|| {
                self.call_signature(
                    callee,
                    expected,
                    crate::call_resolution::CallArgumentEvidence::default(),
                )
                .map(|(_, _, return_type, _)| return_type)
            })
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
