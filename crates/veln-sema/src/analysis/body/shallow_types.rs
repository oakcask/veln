use super::control_flow_results::{ControlFlowResultJoin, contribute_control_flow_result};
use super::*;

struct ShallowTypeQuery {
    locals: Vec<(String, Type)>,
    retry: bool,
}

impl std::ops::Deref for ShallowTypeQuery {
    type Target = Vec<(String, Type)>;
    fn deref(&self) -> &Self::Target {
        &self.locals
    }
}
impl std::ops::DerefMut for ShallowTypeQuery {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.locals
    }
}

impl<'a> FunctionChecker<'a> {
    pub(super) fn numeric_operand_type(
        &self,
        expected_result: Option<&ExpectedType>,
        operands: &[&Expr],
    ) -> Option<Type> {
        if expected_result.is_some_and(|expected| expected.ty == Type::float()) {
            return Some(Type::float());
        }
        let mut complete = true;
        for expr in operands {
            match self.shallow_expr_type(expr) {
                Some(ty) if ty == Type::float() => return Some(ty),
                Some(ty) if !ty.contains_unknown() => {}
                _ => complete = false,
            }
        }
        // Failure to answer this read-only query is not an Int constraint.
        // The checker can type those operands once without a fabricated result
        // context, then validate the numeric operation using the actual types.
        complete.then(Type::int)
    }

    fn shallow_generic_function(&self, callee: &Expr) -> Option<&FunctionSignature> {
        if !matches!(callee.kind, ExprKind::NamePath { .. }) {
            return None;
        }
        if let Some([name]) = callee.callee_name_path()
            && let Some(index) = self.visible_binding_index(name)
        {
            return self.bindings[index]
                .generic_scheme
                .as_deref()
                .filter(|function| {
                    crate::call_resolution::generic::in_direct_scope(function, self.environment)
                });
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
        self.shallow_expr_type_with_expected(
            expr,
            None,
            &mut ShallowTypeQuery {
                locals: Vec::new(),
                retry: true,
            },
        )
    }

    pub(super) fn probe_generic_argument(&self, expr: &Expr, expected: &Type) -> Option<Type> {
        let actual = self.shallow_expr_type_with_expected(
            expr,
            Some(expected),
            &mut ShallowTypeQuery {
                locals: Vec::new(),
                retry: false,
            },
        );
        #[cfg(test)]
        if actual.is_none() {
            crate::call_resolution::generic::inference_work::record_probe_miss();
        }
        actual
    }

    fn shallow_expr_type_with_expected(
        &self,
        expr: &Expr,
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        if let Some(ty) = shallow_literal_type(expr) {
            return Some(ty);
        }
        match &expr.kind {
            ExprKind::NamePath { segments, .. } => {
                self.shallow_function_value_or_name_type(expr, segments, expected, locals)
            }
            ExprKind::Prefix { op, expr } => self.shallow_prefix_type(*op, expr, expected, locals),
            ExprKind::Binary { op, left, right } => {
                self.shallow_binary_type(*op, left, right, expected, locals)
            }
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                self.shallow_body_type(body, expected, locals)
            }
            ExprKind::If {
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => self.shallow_if_type(
                then_branch,
                else_if_branches,
                else_branch.as_deref(),
                expected,
                locals,
            ),
            ExprKind::Match { scrutinee, arms } => {
                self.shallow_match_type(scrutinee, arms, expected, locals)
            }
            ExprKind::Record(fields) => self.shallow_record_type(fields, expected, locals),
            ExprKind::Call { callee, args } => {
                self.shallow_call_type(callee, &args.iter().collect::<Vec<_>>(), expected, locals)
            }
            ExprKind::FieldAccess { base, field, .. } => self
                .shallow_expr_type_with_expected(base, None, locals)?
                .record_field(field)
                .cloned(),
            ExprKind::List(items) => self.shallow_list_type(items, expected, locals),
            _ => None,
        }
    }

    fn shallow_function_value_or_name_type(
        &self,
        expr: &Expr,
        segments: &[String],
        expected: Option<&Type>,
        locals: &[(String, Type)],
    ) -> Option<Type> {
        if let Some(instance) = self.checked_call_types.generic_values.get(&expr.node_id) {
            return Some(instance.ty.clone());
        }
        if !matches!(segments, [name] if locals.iter().any(|(local, _)| local == name))
            && let Some(function) = self.shallow_generic_function(expr)
        {
            // Unselected schemes contribute their fixed shape, not rigid
            // declaration binders that could masquerade as independent bounds.
            // This query never publishes the selected instance or local facts.
            return crate::call_resolution::generic::function_value_inference_type(
                function,
                expected,
                &self.environment.adts,
            );
        }
        self.shallow_scoped_name_type(segments, locals)
    }

    fn shallow_if_type(
        &self,
        then_branch: &Expr,
        else_if_branches: &[veln_ast::IfBranch],
        else_branch: Option<&Expr>,
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        if else_branch.is_none() {
            return Some(Type::unit());
        }
        self.shallow_branch_types(
            std::iter::once(then_branch)
                .chain(else_if_branches.iter().map(|branch| &branch.expr))
                .chain(else_branch),
            expected,
            locals,
        )
    }

    fn shallow_scoped_name_type(
        &self,
        segments: &[String],
        locals: &[(String, Type)],
    ) -> Option<Type> {
        if let [name] = segments
            && let Some((_, ty)) = locals.iter().rev().find(|(local, _)| local == name)
        {
            return Some(ty.clone());
        }
        self.shallow_name_path_type(segments)
    }

    fn shallow_prefix_type(
        &self,
        op: veln_ast::PrefixOp,
        expr: &Expr,
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        match op {
            veln_ast::PrefixOp::Negate => {
                self.shallow_expr_type_with_expected(expr, expected, locals)
            }
            veln_ast::PrefixOp::Not => Some(Type::bool()),
            veln_ast::PrefixOp::BitwiseNot => Some(Type::int()),
        }
    }

    fn shallow_binary_type(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        match op {
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide => {
                let left = self.shallow_expr_type_with_expected(left, None, locals);
                let right = self.shallow_expr_type_with_expected(right, None, locals);
                if expected == Some(&Type::float())
                    || left.as_ref() == Some(&Type::float())
                    || right.as_ref() == Some(&Type::float())
                {
                    Some(Type::float())
                } else if left == Some(Type::int()) && right == Some(Type::int()) {
                    Some(Type::int())
                } else {
                    None
                }
            }
            BinaryOp::Or
            | BinaryOp::And
            | BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual => Some(Type::bool()),
            BinaryOp::BitwiseOr
            | BinaryOp::BitwiseXor
            | BinaryOp::BitwiseAnd
            | BinaryOp::ShiftLeft
            | BinaryOp::ShiftRight
            | BinaryOp::ShiftRightLogical
            | BinaryOp::Remainder => Some(Type::int()),
            BinaryOp::PipeGreater => self.shallow_pipeline_type(left, right, expected, locals),
        }
    }

    fn shallow_pipeline_type(
        &self,
        left: &Expr,
        right: &Expr,
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        // Use the same named-call boundary and first-argument insertion
        // as infer_pipeline, without cloning the expression trees.
        let ExprKind::Call { callee, args } = &right.kind else {
            return None;
        };
        if !matches!(callee.kind, ExprKind::NamePath { .. }) {
            return None;
        }
        let args = std::iter::once(left).chain(args.iter()).collect::<Vec<_>>();
        self.shallow_call_type(callee, &args, expected, locals)
    }

    fn shallow_list_type(
        &self,
        items: &[Expr],
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        let element = expected.and_then(Type::vec_part);
        let mut joined: Option<AggregateTypeJoin> = None;
        let mut first = None;
        for item in items {
            let actual = self.shallow_expr_type_with_expected(item, element, locals)?;
            if let Some(joined) = &mut joined {
                if !joined.try_join(&self.environment.adts, &actual) {
                    return None;
                }
            } else if let Some(previous) = first.as_ref() {
                let mut next = AggregateTypeJoin::new(&self.environment.adts, previous)?;
                if !next.try_join(&self.environment.adts, &actual) {
                    return None;
                }
                joined = Some(next);
            } else {
                first = Some(actual);
            }
        }
        let item = if let Some(joined) = joined {
            joined.resolved_result_type()?
        } else {
            first.unwrap_or_else(|| element.cloned().unwrap_or(Type::Unknown))
        };
        Some(Type::vec(item))
    }

    fn shallow_body_type(
        &self,
        body: &[veln_ast::BodyLine],
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        // The query owns a lightweight lexical stack, not checker bindings.
        // Restore it even when the tail cannot supply a type.
        let start = locals.len();
        let result = (|| {
            for (index, line) in body.iter().enumerate() {
                match &line.kind {
                    veln_ast::BodyLineKind::Let {
                        pattern,
                        annotation,
                        expr,
                        ..
                    } => {
                        let annotation = annotation.as_ref().and_then(|text| {
                            let ty = parse_type_annotation(text).ok()?;
                            Some(self.environment.canonicalize_type_annotation_in_owner(
                                ty,
                                self.function.module_name.as_deref(),
                                self.function.package_name.as_deref(),
                            ))
                        });
                        let ty = self
                            .shallow_expr_type_with_expected(expr, annotation.as_ref(), locals)
                            .unwrap_or(Type::Unknown);
                        // An unknown initializer must still shadow outer names,
                        // but cannot hide an independently known tail result.
                        self.shallow_pattern_bindings(pattern, &annotation.unwrap_or(ty), locals);
                    }
                    veln_ast::BodyLineKind::Expr { expr } if index + 1 == body.len() => {
                        return self.shallow_expr_type_with_expected(expr, expected, locals);
                    }
                    _ => {}
                }
            }
            Some(Type::unit())
        })();
        locals.truncate(start);
        result
    }

    fn shallow_pattern_bindings(
        &self,
        pattern: &Pattern,
        ty: &Type,
        locals: &mut ShallowTypeQuery,
    ) {
        match &pattern.kind {
            veln_ast::PatternKind::Binding(name) => locals.push((name.clone(), ty.clone())),
            veln_ast::PatternKind::Record(fields) => {
                for field in fields {
                    self.shallow_pattern_bindings(
                        &field.pattern,
                        ty.record_field(&field.name).unwrap_or(&Type::Unknown),
                        locals,
                    );
                }
            }
            veln_ast::PatternKind::Constructor { name, args, .. } => {
                let constructor = self
                    .environment
                    .adts
                    .descriptor_for_type_prefer_module(ty, self.function.module_name.as_deref())
                    .and_then(|descriptor| {
                        self.environment.adts.constructor_for_descriptor(
                            name,
                            descriptor,
                            self.function.module_name.as_deref(),
                            &self.resolution_uses,
                        )
                    });
                for (index, pattern) in args.iter().enumerate() {
                    let payload = constructor
                        .and_then(|constructor| adt::payload_type(ty, constructor, index));
                    self.shallow_pattern_bindings(
                        pattern,
                        payload.as_ref().unwrap_or(&Type::Unknown),
                        locals,
                    );
                }
            }
            _ => {}
        }
    }

    fn shallow_branch_types<'e>(
        &self,
        branches: impl Iterator<Item = &'e Expr>,
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        let mut joined = ControlFlowResultJoin::new(Type::Unknown);
        for branch in branches {
            let actual = self.shallow_expr_type_with_expected(branch, expected, locals)?;
            if !contribute_control_flow_result(&self.environment.adts, &mut joined, &actual) {
                return None;
            }
        }
        Some(joined.materialize())
    }

    fn shallow_match_type(
        &self,
        scrutinee: &Expr,
        arms: &[veln_ast::MatchArm],
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        let scrutinee = self
            .shallow_expr_type_with_expected(scrutinee, None, locals)
            .unwrap_or(Type::Unknown);
        let mut joined = ControlFlowResultJoin::new(Type::Unknown);
        for arm in arms {
            let start = locals.len();
            self.shallow_pattern_bindings(&arm.pattern, &scrutinee, locals);
            let actual = self.shallow_expr_type_with_expected(&arm.expr, expected, locals);
            locals.truncate(start);
            if !contribute_control_flow_result(&self.environment.adts, &mut joined, &actual?) {
                return None;
            }
        }
        Some(joined.materialize())
    }

    fn shallow_record_type(
        &self,
        fields: &[RecordField],
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        fields
            .iter()
            .map(|field| {
                Some((
                    field.name.clone(),
                    self.shallow_expr_type_with_expected(
                        &field.expr,
                        expected.and_then(|ty| ty.record_field(&field.name)),
                        locals,
                    )?,
                ))
            })
            .collect::<Option<Vec<_>>>()
            .map(Type::Record)
    }

    fn shallow_call_type(
        &self,
        callee: &Expr,
        args: &[&Expr],
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        if let Some([name]) = callee.callee_name_path()
            && let Some((_, ty)) = locals.iter().rev().find(|(local, _)| local == name)
        {
            return ty.function_parts().map(|(_, result)| result.clone());
        }
        if matches!(callee.kind, ExprKind::TypeApply { .. })
            && let Some(scheme) = self.local_generic_scheme(callee)
        {
            let arguments = crate::call_resolution::generic::explicit_arguments(
                callee,
                self.function,
                self.environment,
            )?;
            if !crate::call_resolution::generic::in_direct_scope(&scheme, self.environment) {
                return None;
            }
            return (arguments.len() == scheme.type_parameters.len()
                && args.len() == scheme.params.len())
            .then(|| crate::call_resolution::generic::instantiate(&scheme, &arguments).1);
        }
        if let Some(function) = self.shallow_generic_function(callee) {
            return self.shallow_inferred_generic_result(function, args, expected, locals);
        }
        self.shallow_constructor_type(callee, args, expected, locals)
            .or_else(|| {
                self.call_signature(
                    callee,
                    expected,
                    crate::call_resolution::CallArgumentEvidence::default(),
                )
                .map(|(_, _, return_type, _)| return_type)
            })
    }

    fn shallow_inferred_generic_result(
        &self,
        function: &FunctionSignature,
        args: &[&Expr],
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
    ) -> Option<Type> {
        if args.len() != function.params.len() {
            return None;
        }
        crate::call_resolution::generic::infer_instance(
            function,
            expected,
            &self.environment.adts,
            locals.retry,
            |index, param, retry| {
                let previous = std::mem::replace(&mut locals.retry, retry);
                let actual = self.shallow_expr_type_with_expected(args[index], Some(param), locals);
                locals.retry = previous;
                actual
            },
        )
        .map(|progress| {
            if locals.retry {
                progress.into_result_type()
            } else {
                progress.instance.result
            }
        })
    }

    fn shallow_constructor_type(
        &self,
        callee: &Expr,
        args: &[&Expr],
        expected: Option<&Type>,
        locals: &mut ShallowTypeQuery,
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
            let actual = self.shallow_expr_type_with_expected(arg, Some(&param), locals)?;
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

fn shallow_literal_type(expr: &Expr) -> Option<Type> {
    match &expr.kind {
        ExprKind::StringLiteral(_) => Some(Type::string()),
        ExprKind::IntLiteral(_) => Some(Type::int()),
        ExprKind::FloatLiteral { .. } => Some(Type::float()),
        ExprKind::BoolLiteral(_) => Some(Type::bool()),
        ExprKind::Unit => Some(Type::unit()),
        _ => None,
    }
}
