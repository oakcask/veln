use super::*;

impl<'a> FunctionChecker<'a> {
    pub(super) fn check_defer_line(
        &mut self,
        line: &BodyLine,
        body: &[BodyLine],
        keyword_span: &SourceSpan,
        block_span: &SourceSpan,
    ) {
        if let Some(containing_block_span) = self.defer_blocks.last().cloned() {
            self.push_defer_restriction_diagnostic(DeferRestrictionDiagnostic {
                id: "defer.nested",
                message: "deferred block cannot register another deferred block".to_string(),
                node_id: line.node_id.display("defer"),
                span: keyword_span.clone(),
                reason: "nested_defer",
                repair: "Move the nested `defer` to a cleanup-region body.",
                repair_span: containing_block_span,
            });
        }

        self.defer_blocks.push(block_span.clone());
        self.defer_capture_boundaries.push(self.bindings.len());
        let actual = self.infer_scoped_body(body, None);
        self.defer_capture_boundaries
            .pop()
            .expect("defer capture boundary");
        self.defer_blocks.pop();

        if actual != Type::Unknown
            && !is_assignable_with_registry(&Type::unit(), &actual, &self.environment.adts)
        {
            let result_span = body
                .last()
                .and_then(|line| match &line.kind {
                    BodyLineKind::Expr { expr } => Some(expr.span.clone()),
                    BodyLineKind::Let { .. } | BodyLineKind::Defer { .. } => None,
                })
                .unwrap_or_else(|| block_span.clone());
            self.push_defer_restriction_diagnostic(DeferRestrictionDiagnostic {
                id: "defer.non_unit",
                message: format!(
                    "deferred block must have type `()`, but found `{}`",
                    actual.render()
                ),
                node_id: line.node_id.display("defer"),
                span: result_span,
                reason: "non_unit_result",
                repair: "End the deferred block with `()` so cleanup cannot replace the region value.",
                repair_span: block_span.clone(),
            });
        }
    }

    pub(in super::super) fn infer_begin_body(
        &mut self,
        body: &[BodyLine],
        expected: Option<&ExpectedType>,
    ) -> Type {
        self.infer_scoped_body(body, expected)
    }

    fn infer_scoped_body(&mut self, body: &[BodyLine], expected: Option<&ExpectedType>) -> Type {
        let saved_diagnostics = self.diagnostics.len();
        let saved_bindings = self.bindings.len();
        let saved_invalid_binding_recoveries = self.invalid_binding_recoveries.len();
        let saved_omitted_bindings = self.omitted_local_bindings.len();
        self.local_name_scopes.push(Vec::new());

        let mut result = Type::unit();
        for (index, line) in body.iter().enumerate() {
            if let Some(expr) = self.check_statement_line(line) {
                let tail_expected = (index + 1 == body.len()).then_some(expected).flatten();
                let projected_expected =
                    self.project_admitted_body_expectation(expr, tail_expected);
                let actual = self.infer_expr(expr, projected_expected.as_ref().or(tail_expected));
                if index + 1 == body.len() {
                    result = actual;
                }
            }
        }

        self.check_omitted_local_inference_from(saved_omitted_bindings);
        self.omitted_local_bindings.truncate(saved_omitted_bindings);
        self.remove_scoped_suppressed_diagnostics(saved_diagnostics);
        self.truncate_bindings(saved_bindings);
        self.invalid_binding_recoveries
            .truncate(saved_invalid_binding_recoveries);
        self.restore_scoped_local_names();
        result
    }

    fn restore_scoped_local_names(&mut self) {
        for (name, previous) in self
            .local_name_scopes
            .pop()
            .expect("scoped body name frame")
            .into_iter()
            .rev()
        {
            if let Some(previous) = previous {
                self.local_names.insert(name, previous);
            } else {
                self.local_names.remove(&name);
            }
        }
    }

    fn project_admitted_body_expectation(
        &self,
        expr: &Expr,
        expected: Option<&ExpectedType>,
    ) -> Option<ExpectedType> {
        expected
            .filter(|expected| matches!(expected.source, ExpectedTypeSource::AdmittedAggregate))
            .map(|expected| {
                let mut projected = expected.clone();
                projected.ty = crate::aggregate_type_join::expression_admitted_context(
                    expr,
                    &expected.ty,
                    &self.environment.adts,
                    self.function.module_name.as_deref(),
                    &self.resolution_uses,
                    &|name| self.projection_local_context(name),
                );
                projected
            })
    }
}
