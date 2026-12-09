use super::*;

impl CoreLowerer<'_> {
    pub(in crate::lowering) fn shallow_expr_type(&self, expr: &Expr) -> Option<CoreType> {
        if let Some(cached) = self.shallow_type_cache.borrow().get(&expr.node_id) {
            return cached.clone();
        }
        let ty = self.uncached_shallow_expr_type(expr);
        self.shallow_type_cache
            .borrow_mut()
            .insert(expr.node_id, ty.clone());
        ty
    }

    fn uncached_shallow_expr_type(&self, expr: &Expr) -> Option<CoreType> {
        match &expr.kind {
            ExprKind::StringLiteral(_)
            | ExprKind::IntLiteral(_)
            | ExprKind::FloatLiteral { .. }
            | ExprKind::BoolLiteral(_)
            | ExprKind::Unit => self.shallow_literal_type(expr),
            ExprKind::Record(_) | ExprKind::List(_) => self.shallow_collection_type(expr),
            ExprKind::NamePath { segments, .. } => self.shallow_name_path_type(segments),
            ExprKind::FieldAccess { base, field, .. } => self
                .shallow_expr_type(base)
                .and_then(|ty| ty.record_field(field).cloned()),
            ExprKind::Call { callee, args } => self.shallow_call_type(callee, args),
            ExprKind::Prefix {
                op: veln_ast::PrefixOp::Negate,
                expr,
            } => self
                .shallow_expr_type(expr)
                .filter(|ty| *ty == CoreType::int() || *ty == CoreType::float()),
            ExprKind::Binary {
                op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
                left,
                right,
            } => {
                let left = self.shallow_expr_type(left)?;
                let right = self.shallow_expr_type(right)?;
                if [left.clone(), right.clone()]
                    .iter()
                    .all(|ty| *ty == CoreType::int() || *ty == CoreType::float())
                {
                    Some(if left == CoreType::float() || right == CoreType::float() {
                        CoreType::float()
                    } else {
                        CoreType::int()
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn shallow_literal_type(&self, expr: &Expr) -> Option<CoreType> {
        match &expr.kind {
            ExprKind::StringLiteral(_) => Some(CoreType::string()),
            ExprKind::IntLiteral(_) => Some(CoreType::int()),
            ExprKind::FloatLiteral { .. } => Some(CoreType::float()),
            ExprKind::BoolLiteral(_) => Some(CoreType::bool()),
            ExprKind::Unit => Some(CoreType::unit()),
            _ => unreachable!("shallow literal dispatcher received another expression kind"),
        }
    }

    fn shallow_collection_type(&self, expr: &Expr) -> Option<CoreType> {
        match &expr.kind {
            ExprKind::Record(fields) => fields
                .iter()
                .map(|field| {
                    self.shallow_expr_type(&field.expr)
                        .map(|ty| (field.name.clone(), ty))
                })
                .collect::<Option<Vec<_>>>()
                .map(CoreType::Record),
            ExprKind::List(items) => items
                .first()
                .and_then(|item| self.shallow_expr_type(item))
                .map(CoreType::vec),
            _ => unreachable!("shallow collection dispatcher received another expression kind"),
        }
    }

    fn shallow_name_path_type(&self, segments: &[String]) -> Option<CoreType> {
        match segments {
            [name] => self
                .bindings
                .iter()
                .rev()
                .find(|binding| binding.name == *name)
                .map(|binding| binding.ty.clone())
                .or_else(|| {
                    self.environment
                        .unqualified_function_in_owner(
                            name,
                            self.function.module_name.as_deref(),
                            self.function.package_name.as_deref(),
                        )
                        .found()
                        .map(|function| core_type(&function.ty()))
                }),
            _ => self
                .environment
                .function_path_in_owner(
                    segments,
                    self.function.module_name.as_deref(),
                    self.function.package_name.as_deref(),
                )
                .map(|function| core_type(&function.ty())),
        }
    }

    fn shallow_call_type(&self, callee: &Expr, args: &[Expr]) -> Option<CoreType> {
        if let Some(list_type) = self.shallow_list_cons_type(callee, args) {
            return Some(list_type);
        }
        if let Some(constructed_type) = self.shallow_constructor_type(callee, args) {
            return Some(constructed_type);
        }
        self.shallow_callable_return_type(callee, args)
    }

    fn shallow_list_cons_type(&self, callee: &Expr, args: &[Expr]) -> Option<CoreType> {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return None;
        };
        if !matches!(segments.as_slice(), [name] if name == "list_cons") {
            return None;
        }
        args.first()
            .and_then(|arg| self.shallow_expr_type(arg))
            .map(|item| CoreType::named("List", vec![item]))
    }

    fn shallow_constructor_type(&self, callee: &Expr, args: &[Expr]) -> Option<CoreType> {
        let ExprKind::NamePath { segments, .. } = &callee.kind else {
            return None;
        };
        let ConstructorLookup::Found(constructor) = self.environment.adts.constructor(
            segments,
            self.function.module_name.as_deref(),
            &self.environment.uses,
        ) else {
            return None;
        };
        let payloads = args
            .iter()
            .map(|arg| self.shallow_expr_type(arg).unwrap_or(CoreType::Unknown))
            .collect::<Vec<_>>();
        Some(adt::core_constructed_type(constructor, &payloads))
    }

    fn shallow_callable_return_type(&self, callee: &Expr, args: &[Expr]) -> Option<CoreType> {
        let first = args.first().and_then(|arg| self.shallow_expr_type(arg));
        let second = args.get(1).and_then(|arg| self.shallow_expr_type(arg));
        let third = args.get(2).and_then(|arg| self.shallow_expr_type(arg));
        self.core_call_signature(
            callee,
            None,
            crate::call_resolution::CallArgumentEvidence {
                first: first.as_ref(),
                second: second.as_ref(),
                third: third.as_ref(),
            },
        )
        .map(|signature| signature.return_type)
    }
}
