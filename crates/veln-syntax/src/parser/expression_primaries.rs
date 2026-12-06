use super::*;

impl<'a> ExprParser<'a> {
    pub(super) fn parse_primary(&mut self) -> Expr {
        let Some(token) = self.tokens.get(self.cursor).cloned() else {
            return self.missing_expr();
        };

        match token.kind {
            TokenKind::Underscore | TokenKind::Hole => self.parse_hole_primary(token),
            TokenKind::String => self.parse_literal_primary(token, ExprKind::StringLiteral),
            TokenKind::Int => self.parse_literal_primary(token, ExprKind::IntLiteral),
            TokenKind::Float => self.parse_float_primary(token),
            TokenKind::Ident => self.parse_ident_primary(token),
            TokenKind::Callsite | TokenKind::Handler => self.parse_name_path(),
            TokenKind::Perform => self.parse_perform_primary(token),
            TokenKind::Handle if self.peek_kind(1) == Some(TokenKind::DoubleColon) => {
                self.parse_name_path()
            }
            TokenKind::Handle => self.parse_handle_primary(token),
            TokenKind::Decode => self.parse_schema_decode_primary(token),
            TokenKind::Encode => self.parse_schema_encode_primary(token),
            TokenKind::LParen => self.parse_group_or_unit_primary(),
            TokenKind::LBrace => self.parse_record_or_dict_primary(),
            TokenKind::LBracket => self.parse_list(),
            TokenKind::Match => self.parse_match(),
            TokenKind::If => self.parse_if(),
            TokenKind::Begin => self.parse_begin(),
            _ => self.parse_missing_primary(token),
        }
    }

    fn parse_float_primary(&mut self, token: Token) -> Expr {
        let spelling = token.text.clone();
        let bits = self.float_literal_bits(&token);
        self.parse_literal_primary(token, |_| ExprKind::FloatLiteral { spelling, bits })
    }

    fn parse_ident_primary(&mut self, token: Token) -> Expr {
        if token.text == crate::VALIDATE_MARKER
            && self.tokens.get(self.cursor + 1).is_some_and(|next| {
                is_contextual_identifier(next.kind) || next.kind == TokenKind::From
            })
        {
            self.parse_schema_validate_primary(token)
        } else {
            self.parse_name_path()
        }
    }

    pub(super) fn parse_perform_primary(&mut self, token: Token) -> Expr {
        let start = token.range;
        self.bump();
        let (path, effect_span, operation, operation_span, path_recovered) =
            self.parse_perform_path(start);
        let open_recovered = self
            .expect_expr_token(
                TokenKind::LParen,
                "parse.perform_expression",
                "perform expression is missing `(`",
                vec!["("],
            )
            .is_none();
        let (args, end, close_recovered) = self.parse_parenthesized_arguments(
            start,
            "parse.perform_argument",
            "perform argument is missing `,` or `)`",
        );
        if close_recovered {
            self.error_current(
                "parse.perform_expression",
                "perform expression is missing `)`",
                vec![")"],
                RecoveryStrategy::InsertToken,
                Some(")"),
            );
        }
        Expr {
            span: self.source.span(start.cover(end)),
            kind: ExprKind::Perform {
                effect: path,
                effect_span,
                operation,
                operation_span,
                recovered: path_recovered || open_recovered || close_recovered,
                args,
            },
        }
    }

    fn parse_perform_path(
        &mut self,
        perform_start: TextRange,
    ) -> (Vec<String>, SourceSpan, String, SourceSpan, bool) {
        let path_diagnostic_count = self.diagnostics.len();
        let effect_start = self.tokens.get(self.cursor).map_or_else(
            || TextRange::at(self.recovery_end.unwrap_or_else(|| self.source.len())),
            |token| token.range,
        );
        let mut path = self.parse_name_path_segments("perform_expression", "effect operation path");
        if path.len() < 2 {
            self.error_current(
                "parse.perform_expression",
                "perform expression requires `Effect::operation`",
                vec!["effect operation path"],
                RecoveryStrategy::InsertToken,
                Some("("),
            );
        }
        let operation = path.pop().unwrap_or_default();
        let effect_end = if path.is_empty() {
            effect_start
        } else {
            self.tokens
                .get(self.cursor.saturating_sub(3))
                .map_or(effect_start, |token| token.range)
        };
        let effect_span = self.source.span(effect_start.cover(effect_end));
        let operation_span = self
            .previous()
            .map(|token| self.source.span(token.range))
            .unwrap_or_else(|| self.source.span(perform_start));
        let path_recovered = self.diagnostics.len() != path_diagnostic_count;
        (path, effect_span, operation, operation_span, path_recovered)
    }

    pub(super) fn parse_handle_primary(&mut self, token: Token) -> Expr {
        let start = token.range;
        self.bump();
        if self.at(TokenKind::Newline) {
            return self.parse_block_handle(start);
        }

        let body = HandleBody::Expression(Box::new(self.parse_expr(0)));
        self.expect_expr_token(
            TokenKind::With,
            "parse.handle_expression",
            "handle expression is missing `with`",
            vec!["with"],
        );
        if self.eat(TokenKind::Newline).is_some() {
            return self.parse_terminated_handle(start, body);
        }
        let entry = self.parse_handler_entry();
        let end = TextRange::new(entry.span.start.offset, entry.span.end.offset);
        Expr {
            span: self.source.span(start.cover(end)),
            kind: ExprKind::Handle {
                body,
                entries: vec![entry],
                terminated: false,
            },
        }
    }

    fn parse_block_handle(&mut self, start: TextRange) -> Expr {
        let header_end = self.bump().range;
        if self.cleanup_depth >= MAX_CLEANUP_NESTING {
            self.report_cleanup_nesting_limit();
            let end = self.skip_cleanup_region(header_end);
            return Expr {
                span: self.source.span(start.cover(end)),
                kind: ExprKind::Handle {
                    body: HandleBody::Block {
                        body: Vec::new(),
                        block_span: self.source.span(TextRange::new(header_end.end, end.start)),
                    },
                    entries: Vec::new(),
                    terminated: true,
                },
            };
        }
        self.cleanup_depth += 1;
        let body = self.parse_handled_block_body(header_end);
        self.expect_expr_token(
            TokenKind::With,
            "parse.handle_expression",
            "handled block is missing `with`",
            vec!["with"],
        );
        self.expect_expr_token(
            TokenKind::Newline,
            "parse.handle_expression",
            "handled block requires a newline after `with`",
            vec!["newline"],
        );
        let handle = self.parse_terminated_handle(start, body);
        self.cleanup_depth -= 1;
        handle
    }

    fn parse_handled_block_body(&mut self, header_end: TextRange) -> HandleBody {
        let mut body = Vec::new();
        self.eat_newlines();
        while !self.at(TokenKind::With)
            && !self.at(TokenKind::End)
            && !self.at_cleanup_region_boundary()
            && !self.is_at_end()
        {
            body.push(self.parse_cleanup_body_line());
            self.eat_newlines();
        }
        let block_end = self
            .tokens
            .get(self.cursor)
            .map_or_else(
                || self.recovery_end.unwrap_or_else(|| self.source.len()),
                |token| token.range.start,
            )
            .max(header_end.end);
        HandleBody::Block {
            body,
            block_span: self.source.span(TextRange::new(header_end.end, block_end)),
        }
    }

    fn parse_terminated_handle(&mut self, start: TextRange, body: HandleBody) -> Expr {
        let entries = self.parse_terminated_handler_entries();
        if entries.is_empty() {
            self.error_current(
                "parse.handle_entry_required",
                "multiple-handler expression requires at least one handler entry",
                vec!["handler application"],
                RecoveryStrategy::InsertToken,
                Some("end"),
            );
        }
        let end = self.parse_terminated_handle_end(&entries, start);
        Expr {
            span: self.source.span(start.cover(end)),
            kind: ExprKind::Handle {
                body,
                entries,
                terminated: true,
            },
        }
    }

    fn parse_terminated_handler_entries(&mut self) -> Vec<HandlerEntry> {
        let mut entries = Vec::new();
        let mut previous_had_comma = true;
        self.eat_newlines();
        while !self.at(TokenKind::End) && !self.at_cleanup_region_boundary() && !self.is_at_end() {
            if !entries.is_empty() && !previous_had_comma {
                self.error_current(
                    "parse.handle_entry",
                    "handler entries must be separated by commas",
                    vec![","],
                    RecoveryStrategy::InsertToken,
                    Some(","),
                );
            }
            let entry = self.parse_handler_entry();
            previous_had_comma = self.eat(TokenKind::Comma).is_some();
            entries.push(entry);
            self.parse_terminated_handler_entry_end();
            self.eat_newlines();
        }
        entries
    }

    fn parse_terminated_handler_entry_end(&mut self) {
        if self.eat(TokenKind::Newline).is_some() {
            return;
        }
        self.error_current(
            "parse.handle_entry",
            "handler entries must occupy separate lines",
            vec!["newline"],
            RecoveryStrategy::InsertToken,
            Some("newline"),
        );
        while !self.at(TokenKind::Newline) && !self.at(TokenKind::End) && !self.is_at_end() {
            self.bump();
        }
        self.eat(TokenKind::Newline);
    }

    fn parse_terminated_handle_end(
        &mut self,
        entries: &[HandlerEntry],
        fallback: TextRange,
    ) -> TextRange {
        let close = self.eat(TokenKind::End);
        if close.is_none() {
            self.error_current(
                "parse.handle_missing_end",
                "multiple-handler expression is missing `end`",
                vec!["end"],
                RecoveryStrategy::CloseBlock,
                Some("end"),
            );
        }
        close
            .map(|token| token.range)
            .or_else(|| {
                entries
                    .last()
                    .map(|entry| TextRange::new(entry.span.start.offset, entry.span.end.offset))
            })
            .unwrap_or(fallback)
    }

    fn parse_handler_entry(&mut self) -> HandlerEntry {
        let Some(handler_token) = self.tokens.get(self.cursor).cloned() else {
            let fallback = self
                .previous()
                .map_or_else(|| TextRange::new(0, 0), |token| token.range);
            if let Some(token) = self.previous().cloned() {
                self.error_at_token(
                    &token,
                    DiagnosticRequest {
                        id: "parse.handle_expression",
                        message: "handle expression is missing a handler application".to_string(),
                        parser_context: "handle_expression",
                        expected: vec!["handler application"],
                        strategy: RecoveryStrategy::InsertToken,
                        anchor: Some("with"),
                        repair_candidates: Vec::new(),
                    },
                );
            }
            let span = self.source.span(fallback);
            return HandlerEntry {
                handler: Vec::new(),
                handler_span: span.clone(),
                args: Vec::new(),
                span,
            };
        };
        let handler_start = handler_token.range;
        let handler = self.parse_name_path_segments("handle_expression", "handler name");
        let handler_end = self.previous().map_or(handler_start, |token| token.range);
        let open = self.expect_expr_token(
            TokenKind::LParen,
            "parse.handle_expression",
            "handle expression is missing handler context arguments",
            vec!["("],
        );
        let (args, end) = if open.is_some() {
            let (args, end, _) = self.parse_parenthesized_arguments(
                handler_end,
                "parse.handle_argument",
                "handler context argument is missing `,` or `)`",
            );
            (args, end)
        } else {
            (Vec::new(), handler_end)
        };
        HandlerEntry {
            handler,
            handler_span: self.source.span(handler_start.cover(handler_end)),
            args,
            span: self.source.span(handler_start.cover(end)),
        }
    }

    fn parse_parenthesized_arguments(
        &mut self,
        fallback_end: TextRange,
        diagnostic_id: &'static str,
        missing_separator_message: &'static str,
    ) -> (Vec<Expr>, TextRange, bool) {
        let mut arguments = Vec::new();
        self.eat_newlines();
        while !self.at_parenthesized_argument_boundary() {
            arguments.push(self.parse_expr(0));
            self.eat_newlines();
            if self.eat(TokenKind::Comma).is_some() {
                self.eat_newlines();
                continue;
            }
            if self.at_parenthesized_argument_boundary() {
                break;
            }
            self.error_current(
                diagnostic_id,
                missing_separator_message,
                vec![",", ")"],
                RecoveryStrategy::InsertToken,
                Some(","),
            );
        }
        let close = self.eat(TokenKind::RParen);
        let close_recovered = close.is_none();
        let end = close.map_or_else(
            || arguments.last().map_or(fallback_end, lhs_range),
            |token| token.range,
        );
        (arguments, end, close_recovered)
    }

    fn at_parenthesized_argument_boundary(&self) -> bool {
        matches!(
            self.peek_kind(0),
            Some(
                TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::RBrace
                    | TokenKind::End
                    | TokenKind::With
            )
        ) || self.at_cleanup_region_boundary()
            || self.is_at_end()
    }

    pub(super) fn parse_schema_decode_primary(&mut self, token: Token) -> Expr {
        let start = token.range;
        let diagnostic_count = self.diagnostics.len();
        self.bump();
        let (schema, schema_spans) = self.parse_schema_operation_path("decode");
        self.expect_expr_token(
            TokenKind::From,
            "parse.schema_decode_expression",
            "schema decode expression is missing `from`",
            vec!["from"],
        );
        let input = self.parse_expr(0);
        self.expect_expr_token(
            TokenKind::At,
            "parse.schema_decode_expression",
            "schema decode expression is missing `at`",
            vec!["at"],
        );
        let base = self.parse_expr(0);
        Expr {
            span: self.source.span(start.cover(lhs_range(&base))),
            kind: ExprKind::SchemaDecode {
                schema,
                schema_spans,
                recovered: self.diagnostics.len() != diagnostic_count,
                input: Box::new(input),
                base: Box::new(base),
            },
        }
    }

    pub(super) fn parse_schema_encode_primary(&mut self, token: Token) -> Expr {
        let start = token.range;
        let diagnostic_count = self.diagnostics.len();
        self.bump();
        let (schema, schema_spans) = self.parse_schema_operation_path("encode");
        self.expect_expr_token(
            TokenKind::From,
            "parse.schema_encode_expression",
            "schema encode expression is missing `from`",
            vec!["from"],
        );
        let value = self.parse_expr(0);
        Expr {
            span: self.source.span(start.cover(lhs_range(&value))),
            kind: ExprKind::SchemaEncode {
                schema,
                schema_spans,
                recovered: self.diagnostics.len() != diagnostic_count,
                value: Box::new(value),
            },
        }
    }

    pub(super) fn parse_schema_validate_primary(&mut self, token: Token) -> Expr {
        let start = token.range;
        let diagnostic_count = self.diagnostics.len();
        self.bump();
        let (schema, schema_spans) = self.parse_schema_operation_path("validate");
        self.expect_expr_token(
            TokenKind::From,
            "parse.schema_validate_expression",
            "schema validate expression is missing `from`",
            vec!["from"],
        );
        let value = self.parse_expr(0);
        self.expect_expr_token(
            TokenKind::At,
            "parse.schema_validate_expression",
            "schema validate expression is missing `at`",
            vec!["at"],
        );
        let base = self.parse_expr(0);
        Expr {
            span: self.source.span(start.cover(lhs_range(&base))),
            kind: ExprKind::SchemaValidate {
                schema,
                schema_spans,
                recovered: self.diagnostics.len() != diagnostic_count,
                value: Box::new(value),
                base: Box::new(base),
            },
        }
    }

    pub(super) fn parse_schema_operation_path(
        &mut self,
        operation: &str,
    ) -> (Vec<String>, Vec<SourceSpan>) {
        let mut segments = Vec::new();
        let mut segment_spans = Vec::new();
        let (diagnostic_id, missing_message, incomplete_message) = match operation {
            "encode" => (
                "parse.schema_encode_expression",
                "schema encode expression is missing a schema path",
                "schema encode expression has an incomplete schema path",
            ),
            "validate" => (
                "parse.schema_validate_expression",
                "schema validate expression is missing a schema path",
                "schema validate expression has an incomplete schema path",
            ),
            _ => (
                "parse.schema_decode_expression",
                "schema decode expression is missing a schema path",
                "schema decode expression has an incomplete schema path",
            ),
        };
        if self.at_contextual_identifier() {
            let segment = self.bump();
            segment_spans.push(self.source.span(segment.range));
            segments.push(segment.text);
        } else {
            self.error_current(
                diagnostic_id,
                missing_message,
                vec!["schema path"],
                RecoveryStrategy::InsertToken,
                Some("from"),
            );
        }
        while self.eat(TokenKind::DoubleColon).is_some() {
            if self.at_contextual_identifier() {
                let segment = self.bump();
                segment_spans.push(self.source.span(segment.range));
                segments.push(segment.text);
            } else {
                self.error_current(
                    diagnostic_id,
                    incomplete_message,
                    vec!["schema path segment"],
                    RecoveryStrategy::InsertToken,
                    Some("from"),
                );
                break;
            }
        }
        (segments, segment_spans)
    }

    pub(super) fn parse_hole_primary(&mut self, token: Token) -> Expr {
        self.bump();
        let name = token
            .text
            .strip_prefix('_')
            .and_then(|suffix| (!suffix.is_empty()).then(|| suffix.to_string()));
        let satisfy = self.parse_satisfy_clause();
        Expr {
            kind: ExprKind::Hole { name, satisfy },
            span: self.source.span(token.range),
        }
    }

    pub(super) fn parse_literal_primary(
        &mut self,
        token: Token,
        kind: impl FnOnce(String) -> ExprKind,
    ) -> Expr {
        self.bump();
        Expr {
            kind: kind(token.text),
            span: self.source.span(token.range),
        }
    }

    pub(super) fn parse_group_or_unit_primary(&mut self) -> Expr {
        let start = self.bump();
        self.eat_newlines();
        if let Some(end) = self.eat(TokenKind::RParen) {
            return Expr {
                kind: ExprKind::Unit,
                span: self.source.span(start.range.cover(end.range)),
            };
        }
        let expr = self.parse_expr(0);
        self.eat_newlines();
        let end = self
            .expect_expr_token(
                TokenKind::RParen,
                "parse.group_expression",
                "group expression is missing `)`",
                vec![")"],
            )
            .map_or_else(
                || lhs_range(&expr),
                |token| {
                    self.grouping_open_by_close
                        .insert(token.range.start, start.range.start);
                    token.range
                },
            );
        Expr {
            span: self.source.span(start.range.cover(end)),
            ..expr
        }
    }

    pub(super) fn parse_record_or_dict_primary(&mut self) -> Expr {
        if self.peek_kind(1) == Some(TokenKind::RBrace)
            || (matches!(
                self.peek_kind(1),
                Some(TokenKind::Ident | TokenKind::Callsite)
            ) && self.peek_kind(2) == Some(TokenKind::Colon))
        {
            self.parse_record()
        } else {
            self.parse_dict()
        }
    }

    pub(super) fn parse_missing_primary(&mut self, token: Token) -> Expr {
        if token.kind == TokenKind::Defer {
            self.error_at_token(
                &token,
                DiagnosticRequest {
                    id: "parse.expected_expression",
                    message: "`defer` is only valid as a direct cleanup-body line".to_string(),
                    parser_context: self.context,
                    expected: vec!["expression"],
                    strategy: RecoveryStrategy::SkipToken,
                    anchor: Some("expression"),
                    repair_candidates: Vec::new(),
                },
            );
        }
        self.bump();
        Expr {
            kind: ExprKind::Missing,
            span: self.source.span(token.range),
        }
    }
}
