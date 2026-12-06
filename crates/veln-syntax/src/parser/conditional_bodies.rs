use super::*;

impl<'a> ExprParser<'a> {
    pub(super) fn parse_if(&mut self) -> Expr {
        let diagnostic_start = self.diagnostics.len();
        let start = self.bump().range;
        if self.cleanup_depth >= MAX_CLEANUP_NESTING {
            self.report_cleanup_nesting_limit();
            let end = self.skip_cleanup_region(start);
            return Expr {
                kind: ExprKind::Missing,
                span: self.source.span(start.cover(end)),
            };
        }
        self.cleanup_depth += 1;
        let condition = self.parse_if_condition("if condition is missing an expression");
        let header_end = self.expect_begin_newline("if condition must be followed by a newline");
        self.control_blocks.push(TokenKind::If);
        let then_branch = self.parse_if_branch_body(header_end);
        self.eat_newlines();
        let (else_if_branches, else_branch) = self.parse_else_branches();
        let last_branch = else_branch.as_ref().unwrap_or_else(|| {
            else_if_branches
                .last()
                .map_or(&then_branch, |branch| &branch.expr)
        });
        let end = self.close_if_expression(last_branch);
        self.control_blocks.pop();
        self.cleanup_depth -= 1;
        self.attach_conditional_diagnostic_context(diagnostic_start, start);

        Expr {
            kind: ExprKind::If {
                condition: Box::new(condition),
                then_branch: Box::new(then_branch),
                else_if_branches,
                else_branch: else_branch.map(Box::new),
            },
            span: self.source.span(start.cover(end)),
        }
    }

    fn parse_else_branches(&mut self) -> (Vec<IfBranch>, Option<Expr>) {
        let mut else_if_branches = Vec::new();
        while self.at(TokenKind::Else) {
            let else_token = self.bump();
            if self.at(TokenKind::If) {
                self.bump();
                let condition =
                    self.parse_if_condition("else if condition is missing an expression");
                let header_end =
                    self.expect_begin_newline("else if condition must be followed by a newline");
                let expr = self.parse_if_branch_body(header_end);
                let span = self.source.span(else_token.range.cover(lhs_range(&expr)));
                else_if_branches.push(IfBranch {
                    condition,
                    expr,
                    span,
                });
                self.eat_newlines();
                continue;
            }

            let header_end = self.expect_begin_newline("else must be followed by a newline");
            let else_branch = self.parse_if_branch_body(header_end);
            self.eat_newlines();
            return (else_if_branches, Some(else_branch));
        }
        (else_if_branches, None)
    }

    fn close_if_expression(&mut self, last_branch: &Expr) -> TextRange {
        if let Some(token) = self.eat(TokenKind::End) {
            token.range
        } else {
            self.error_current(
                "parse.if_missing_end",
                "if expression is missing `end`",
                vec!["end"],
                RecoveryStrategy::CloseBlock,
                Some("end"),
            );
            lhs_range(last_branch)
        }
    }

    pub(super) fn parse_if_condition(&mut self, message: &'static str) -> Expr {
        if self.at(TokenKind::Newline)
            || self.at(TokenKind::Else)
            || self.at(TokenKind::End)
            || self.is_at_end()
        {
            self.error_current(
                "parse.if_condition",
                message,
                vec!["condition"],
                RecoveryStrategy::InsertToken,
                Some("condition"),
            );
            return self.missing_expr_at_current();
        }
        self.parse_expr(0)
    }

    fn parse_if_branch_body(&mut self, header_end: TextRange) -> Expr {
        self.eat_newlines();
        let start = self
            .tokens
            .get(self.cursor)
            .map_or(header_end.end, |t| t.range.start);
        let mut body = Vec::new();
        while !self.at(TokenKind::Else)
            && !self.at(TokenKind::End)
            && !matches!(
                self.tokens.get(self.cursor).map(|t| t.kind),
                Some(TokenKind::With | TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace)
            )
            && !self.at_cleanup_region_boundary()
            && !self.is_at_end()
        {
            body.push(self.parse_cleanup_body_line());
            self.eat_newlines();
        }
        if body.is_empty() {
            self.error_current(
                "parse.if_branch",
                "if branch is missing a body line",
                vec!["body line"],
                RecoveryStrategy::InsertToken,
                Some("body line"),
            );
        }
        let end = body.last().map_or(start, |line| match line {
            BodyLine::Expr { expr, .. } | BodyLine::Let { expr, .. } => expr.span.end.offset,
            BodyLine::Defer { span, .. } => span.end.offset,
        });
        let block_end = self.tokens.get(self.cursor).map_or(end, |t| t.range.start);
        Expr {
            kind: ExprKind::BranchBody {
                body,
                block_span: self.source.span(TextRange::new(
                    header_end.end,
                    block_end.max(header_end.end),
                )),
            },
            span: self.source.span(TextRange::new(start, end)),
        }
    }

    fn attach_conditional_diagnostic_context(&mut self, diagnostic_start: usize, start: TextRange) {
        for diagnostic in &mut self.diagnostics[diagnostic_start..] {
            if diagnostic.related.is_empty()
                && matches!(
                    diagnostic.id,
                    "parse.if_branch"
                        | "parse.if_condition"
                        | "parse.if_missing_end"
                        | "parse.expected_newline"
                )
            {
                diagnostic.related.push((
                    "This conditional starts here. Separate headers and body lines with newlines, use `()` for an intentional no-op, and close the conditional with `end`.".to_string(),
                    self.source.span(start),
                ));
            }
        }
    }
}
