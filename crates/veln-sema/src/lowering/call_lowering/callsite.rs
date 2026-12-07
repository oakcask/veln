use super::*;

impl CoreLowerer<'_> {
    pub(in crate::lowering) fn lower_direct_callsite(&self, expr: &Expr) -> CoreExpr {
        if self.function.callsite.is_some() {
            return self.core_expr(
                expr,
                self.parsed_core_type(Type::source_location()),
                CoreExprKind::Local("callsite".to_string()),
            );
        }

        let location = expr.span.resolved_or_generated();

        let string_field = |name: &str, value: String| CoreRecordField {
            node_id: expr.node_id,
            name: name.to_string(),
            expr: self.core_expr(expr, CoreType::string(), CoreExprKind::StringLiteral(value)),
            span: expr.span.clone(),
        };
        let int_field = |name: &str, value: usize| CoreRecordField {
            node_id: expr.node_id,
            name: name.to_string(),
            expr: self.core_expr(
                expr,
                CoreType::int(),
                CoreExprKind::IntLiteral(value.to_string()),
            ),
            span: expr.span.clone(),
        };
        let package = self.function.package_name.clone().unwrap_or_default();
        let module = self.callsite_module_name();
        let fields = vec![
            string_field("package", package),
            string_field("module", module),
            string_field("file", location.file.as_str().to_string()),
            int_field("start_line", location.start.line),
            int_field("start_column", location.start.column),
            int_field("start_offset", location.start.offset),
            int_field("end_line", location.end.line),
            int_field("end_column", location.end.column),
            int_field("end_offset", location.end.offset),
        ];
        self.core_expr(
            expr,
            self.parsed_core_type(Type::source_location()),
            CoreExprKind::Record(fields),
        )
    }

    fn callsite_module_name(&self) -> String {
        self.function
            .module_name
            .as_deref()
            .map(|module_name| {
                self.function.package_name.as_deref().map_or_else(
                    || module_name.to_string(),
                    |package_name| {
                        module_name
                            .strip_prefix(package_name)
                            .and_then(|module_name| module_name.strip_prefix("::"))
                            .unwrap_or(module_name)
                            .to_string()
                    },
                )
            })
            .unwrap_or_default()
    }
}
