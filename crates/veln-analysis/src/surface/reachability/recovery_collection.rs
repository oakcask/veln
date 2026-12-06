use super::*;

impl<'a> ReachableInvalidNameSelector<'a> {
    pub(super) fn new(inputs: &'a ReachabilityInputs<'_>) -> Self {
        let companion_access_targets = companion_function_access_targets(inputs);
        let aliases = inputs.aliases().collect::<Vec<_>>();
        let handlers = inputs.handlers();
        let types = inputs.types().collect::<Vec<_>>();
        let functions = inputs.functions().collect::<Vec<_>>();
        let functions_by_name = index_functions_by_name(&functions);
        let aliases_by_name = index_aliases_by_name(&aliases);
        let types_by_name = index_types_by_name(&types);
        let constructors_by_name = index_constructors_by_name(&types);
        Self {
            import_selections: inputs.import_selections(),
            current_package: None,
            invalid_use_segments: inputs
                .invalid_uses_with_segments()
                .map(|(use_decl, invalid_segments)| {
                    (
                        use_decl_key(use_decl),
                        invalid_segments
                            .iter()
                            .map(|invalid| ReachableInvalidNameSpan::Name(invalid.span.clone()))
                            .collect(),
                    )
                })
                .collect(),
            handlers,
            functions_by_name,
            aliases_by_name,
            types_by_name,
            constructors_by_name,
            invalid_names: inputs.invalid_names().collect(),
            companion_access_targets,
        }
    }

    pub(super) fn collect_function(
        &mut self,
        function: &Function,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        self.current_package.clone_from(&function.package_name);
        let mut local_bindings = function
            .params
            .iter()
            .map(|param| LocalNameBinding(param.name.clone()))
            .collect::<Vec<_>>();
        for param in &function.params {
            self.collect_type_annotation(
                param.ty.as_deref(),
                function.module_name.as_deref(),
                spans,
            );
        }
        self.collect_type_annotation(
            function.return_type.as_deref(),
            function.module_name.as_deref(),
            spans,
        );
        self.collect_body(
            &function.body,
            function.module_name.as_deref(),
            &mut local_bindings,
            spans,
        );
    }

    fn collect_body(
        &mut self,
        body: &[veln_ast::BodyLine],
        current_module: Option<&str>,
        local_bindings: &mut Vec<LocalNameBinding>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        for line in body {
            match &line.kind {
                veln_ast::BodyLineKind::Let {
                    pattern,
                    annotation,
                    expr,
                    ..
                } => {
                    self.collect_pattern(pattern, current_module, spans);
                    self.collect_type_annotation(annotation.as_deref(), current_module, spans);
                    self.collect_expr(expr, current_module, local_bindings, spans);
                    collect_pattern_binding_names(pattern, local_bindings);
                }
                veln_ast::BodyLineKind::Expr { expr } => {
                    self.collect_expr(expr, current_module, local_bindings, spans);
                }
                veln_ast::BodyLineKind::Defer { body, .. } => {
                    let binding_count = local_bindings.len();
                    self.collect_body(body, current_module, local_bindings, spans);
                    local_bindings.truncate(binding_count);
                }
            }
        }
    }

    pub(super) fn collect_type_annotation(
        &mut self,
        annotation: Option<&str>,
        current_module: Option<&str>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        let Some(annotation) = annotation else {
            return;
        };
        let Ok(type_names) = veln_sema::type_annotation_reference_paths(annotation) else {
            return;
        };
        for path in type_names {
            self.select_type_name(&path, current_module, spans);
        }
    }

    pub(super) fn collect_expr(
        &mut self,
        expr: &Expr,
        current_module: Option<&str>,
        local_bindings: &mut Vec<LocalNameBinding>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        match &expr.kind {
            ExprKind::NamePath { segments, .. } => {
                if !is_local_name_path(segments, local_bindings) {
                    self.select_value_name(segments, current_module, spans);
                }
            }
            ExprKind::Hole { .. } => {}
            ExprKind::TypeApply {
                callee, type_args, ..
            } => {
                self.collect_type_apply(callee, type_args, current_module, local_bindings, spans);
            }
            ExprKind::Call { callee, args } => {
                self.collect_call(callee, args, current_module, local_bindings, spans);
            }
            ExprKind::Perform { args, .. } => {
                self.collect_exprs(args, current_module, local_bindings, spans);
            }
            ExprKind::Handle { body, entries } => {
                for entry in entries {
                    self.select_handler(&entry.handler, current_module, spans);
                    self.collect_exprs(&entry.args, current_module, local_bindings, spans);
                }
                self.collect_expr(body, current_module, local_bindings, spans);
            }
            ExprKind::SchemaDecode {
                schema: _,
                input,
                base,
            } => {
                self.collect_expr(input, current_module, local_bindings, spans);
                self.collect_expr(base, current_module, local_bindings, spans);
            }
            ExprKind::SchemaEncode { schema: _, value } => {
                self.collect_expr(value, current_module, local_bindings, spans);
            }
            ExprKind::SchemaValidate {
                schema: _,
                value,
                base,
                ..
            } => {
                self.collect_expr(value, current_module, local_bindings, spans);
                self.collect_expr(base, current_module, local_bindings, spans);
            }
            ExprKind::FieldAccess { base, .. }
            | ExprKind::Try { expr: base, .. }
            | ExprKind::Prefix { expr: base, .. } => {
                self.collect_expr(base, current_module, local_bindings, spans);
            }
            ExprKind::Record(fields) => {
                for field in fields {
                    self.collect_expr(&field.expr, current_module, local_bindings, spans);
                }
            }
            ExprKind::Dict(entries) => {
                for entry in entries {
                    self.collect_expr(&entry.key, current_module, local_bindings, spans);
                    self.collect_expr(&entry.value, current_module, local_bindings, spans);
                }
            }
            ExprKind::List(items) => {
                self.collect_exprs(items, current_module, local_bindings, spans);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect_match(scrutinee, arms, current_module, local_bindings, spans);
            }
            ExprKind::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
            } => {
                self.collect_expr(condition, current_module, local_bindings, spans);
                self.collect_if_branches(
                    then_branch,
                    else_if_branches,
                    else_branch,
                    current_module,
                    local_bindings,
                    spans,
                );
            }
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
                let binding_count = local_bindings.len();
                self.collect_body(body, current_module, local_bindings, spans);
                local_bindings.truncate(binding_count);
            }
            ExprKind::Binary { left, right, .. } => {
                self.collect_expr(left, current_module, local_bindings, spans);
                self.collect_expr(right, current_module, local_bindings, spans);
            }
            ExprKind::Missing
            | ExprKind::StringLiteral(_)
            | ExprKind::IntLiteral(_)
            | ExprKind::FloatLiteral { .. }
            | ExprKind::BoolLiteral(_)
            | ExprKind::Unit => {}
        }
    }

    fn collect_type_apply(
        &mut self,
        callee: &Expr,
        type_args: &[String],
        current_module: Option<&str>,
        local_bindings: &mut Vec<LocalNameBinding>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        self.collect_expr(callee, current_module, local_bindings, spans);
        for type_arg in type_args {
            self.collect_type_annotation(Some(type_arg), current_module, spans);
        }
    }

    fn collect_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        current_module: Option<&str>,
        local_bindings: &mut Vec<LocalNameBinding>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        if let Some(segments) = callee.callee_name_path() {
            if !is_local_name_path(segments, local_bindings) {
                self.select_call_name(segments, current_module, args.len(), spans);
            }
        } else {
            self.collect_expr(callee, current_module, local_bindings, spans);
        }
        self.collect_exprs(args, current_module, local_bindings, spans);
    }

    fn collect_exprs(
        &mut self,
        expressions: &[Expr],
        current_module: Option<&str>,
        local_bindings: &mut Vec<LocalNameBinding>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        for expression in expressions {
            self.collect_expr(expression, current_module, local_bindings, spans);
        }
    }

    fn collect_match(
        &mut self,
        scrutinee: &Expr,
        arms: &[veln_ast::MatchArm],
        current_module: Option<&str>,
        local_bindings: &mut Vec<LocalNameBinding>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        self.collect_expr(scrutinee, current_module, local_bindings, spans);
        for arm in arms {
            self.collect_pattern(&arm.pattern, current_module, spans);
            let binding_count = local_bindings.len();
            collect_pattern_binding_names(&arm.pattern, local_bindings);
            self.collect_expr(&arm.expr, current_module, local_bindings, spans);
            local_bindings.truncate(binding_count);
        }
    }

    fn collect_if_branches(
        &mut self,
        then_branch: &Expr,
        else_if_branches: &[veln_ast::IfBranch],
        else_branch: &Option<Box<Expr>>,
        current_module: Option<&str>,
        local_bindings: &mut Vec<LocalNameBinding>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        self.collect_expr(then_branch, current_module, local_bindings, spans);
        for branch in else_if_branches {
            self.collect_expr(&branch.condition, current_module, local_bindings, spans);
            self.collect_expr(&branch.expr, current_module, local_bindings, spans);
        }
        if let Some(else_branch) = else_branch {
            self.collect_expr(else_branch, current_module, local_bindings, spans);
        }
    }

    pub(super) fn collect_pattern(
        &mut self,
        pattern: &Pattern,
        current_module: Option<&str>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        match &pattern.kind {
            PatternKind::Binding(_) => {}
            PatternKind::Constructor { name, args, .. } => {
                self.select_constructor_name(name, current_module, None, spans);
                for arg in args {
                    self.collect_pattern(arg, current_module, spans);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    self.collect_pattern(&field.pattern, current_module, spans);
                }
            }
            PatternKind::Wildcard
            | PatternKind::StringLiteral(_)
            | PatternKind::IntLiteral(_)
            | PatternKind::FloatLiteral { .. }
            | PatternKind::BoolLiteral(_)
            | PatternKind::Unit => {}
        }
    }

    pub(super) fn select_value_name(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        if self.has_valid_constructor(segments, current_module, None) {
            return;
        }
        if self.select_invalid_import_path(segments, current_module, spans) {
            return;
        }
        if self.has_valid_function(segments, current_module, None) {
            return;
        }
        if self.has_valid_function_alias(segments, current_module) {
            return;
        }
        if same_module_recovery_path(segments) {
            self.select_unique_value_recovery(segments, current_module, spans);
        }
    }

    pub(super) fn select_call_name(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        arg_count: usize,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        if self.has_valid_function(segments, current_module, None)
            || self.has_valid_function_alias(segments, current_module)
            || self.has_valid_constructor(segments, current_module, None)
        {
            return;
        }
        if self.select_invalid_import_path(segments, current_module, spans) {
            return;
        }
        if same_module_recovery_path(segments) {
            self.select_unique_call_recovery(segments, current_module, arg_count, spans);
        }
    }

    pub(super) fn select_type_name(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        if self.has_valid_type(segments, current_module)
            || self.has_valid_type_alias(segments, current_module)
        {
            return;
        }
        if self.select_invalid_import_path(segments, current_module, spans) {
            return;
        }
        if same_module_recovery_path(segments) {
            self.select_unique_type_recovery(segments, current_module, spans);
        }
    }

    pub(super) fn select_constructor_name(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        arg_count: Option<usize>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        if self.has_valid_constructor(segments, current_module, arg_count) {
            return;
        }
        if self.select_invalid_import_path(segments, current_module, spans) {
            return;
        }
        if same_module_recovery_path(segments) {
            self.select_unique_constructor_recovery(segments, current_module, arg_count, spans);
        }
    }

    pub(super) fn select_handler(
        &mut self,
        segments: &[String],
        current_module: Option<&str>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        if let Some(handler) = self.visible_handler(segments, current_module) {
            if spans
                .iter()
                .any(|span| span.is_handler_declaration(handler))
            {
                return;
            }
            spans.push(ReachableInvalidNameSpan::HandlerDeclaration {
                span: handler.span.clone(),
                package_name: handler.package_name.clone(),
                module_name: handler.module_name.clone(),
                name: handler.name.clone(),
            });
            self.collect_handler(handler, spans);
        } else {
            self.select_invalid_import_path(segments, current_module, spans);
        }
    }

    pub(super) fn select_invalid_import_path(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) -> bool {
        let Some(use_decl) = recovery_imported_use_for_path(
            self.import_selections,
            &segments[..segments.len().saturating_sub(1)],
            current_module,
            self.current_package.as_deref(),
        ) else {
            return false;
        };
        spans.extend(
            self.invalid_use_segments
                .get(&use_decl_key(use_decl))
                .into_iter()
                .flat_map(|invalid_spans| invalid_spans.iter().cloned()),
        );
        true
    }

    pub(super) fn collect_handler(
        &mut self,
        handler: &veln_ast::HandlerDecl,
        spans: &mut Vec<ReachableInvalidNameSpan>,
    ) {
        let outer_package =
            std::mem::replace(&mut self.current_package, handler.package_name.clone());
        let current_module = handler.module_name.as_deref();
        let mut local_bindings = handler
            .params
            .iter()
            .map(|param| LocalNameBinding(param.name.clone()))
            .collect::<Vec<_>>();
        for param in &handler.params {
            self.collect_type_annotation(param.ty.as_deref(), current_module, spans);
        }
        for clause in &handler.operation_clauses {
            let binding_count = local_bindings.len();
            local_bindings.extend(
                clause
                    .params
                    .iter()
                    .map(|param| LocalNameBinding(param.name.clone())),
            );
            self.collect_expr(&clause.body, current_module, &mut local_bindings, spans);
            local_bindings.truncate(binding_count);
        }
        self.current_package = outer_package;
    }
}

fn is_local_name_path(segments: &[String], local_bindings: &[LocalNameBinding]) -> bool {
    matches!(segments, [name] if local_bindings.iter().rev().any(|binding| binding.0 == *name))
}
