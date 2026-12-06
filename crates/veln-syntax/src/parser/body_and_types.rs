use super::*;

pub(super) use super::variant_refinement_diagnostics::malformed_refinement_syntax;
pub(super) use super::variant_refinements::build_variant_refinements;

struct ExpressionLineCollector {
    start: TextRange,
    end: TextRange,
    tokens: Vec<Token>,
    delimiter_depth: usize,
    block_stack: Vec<TokenKind>,
    block_delimiter_depths: Vec<usize>,
    handle_candidates: Vec<(bool, usize)>,
    continued_handle_after_with: Option<bool>,
    previous_handle_started_expression: bool,
    previous_kind: Option<TokenKind>,
    at_line_start: bool,
    preserve_enclosing_end: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TypeNesting {
    paren: usize,
    bracket: usize,
    brace: usize,
    angle: usize,
}

struct FunctionTypeScope {
    nesting: TypeNesting,
    unstarted_returns: usize,
    started_returns: usize,
}

impl TypeNesting {
    fn is_top_level(self) -> bool {
        self.paren == 0 && self.bracket == 0 && self.brace == 0 && self.angle == 0
    }

    fn update(&mut self, kind: TokenKind) {
        match kind {
            TokenKind::LParen => self.paren += 1,
            TokenKind::RParen => self.paren = self.paren.saturating_sub(1),
            TokenKind::LBracket => self.bracket += 1,
            TokenKind::RBracket => self.bracket = self.bracket.saturating_sub(1),
            TokenKind::LBrace => self.brace += 1,
            TokenKind::RBrace => self.brace = self.brace.saturating_sub(1),
            TokenKind::Less => self.angle += 1,
            kind if closing_angle_count(kind) > 0 => {
                self.angle = self.angle.saturating_sub(closing_angle_count(kind));
            }
            _ => {}
        }
    }
}

impl ExpressionLineCollector {
    fn new(start: TextRange, preserve_enclosing_end: bool) -> Self {
        Self {
            start,
            end: start,
            tokens: Vec::new(),
            delimiter_depth: 0,
            block_stack: Vec::new(),
            block_delimiter_depths: Vec::new(),
            handle_candidates: Vec::new(),
            continued_handle_after_with: None,
            previous_handle_started_expression: false,
            previous_kind: None,
            at_line_start: false,
            preserve_enclosing_end,
        }
    }

    fn stops_before(&self, parser: &Parser<'_>) -> bool {
        if self.delimiter_depth == 0
            && self.block_stack.is_empty()
            && parser.at(TokenKind::Newline)
            && !self.continues_terminated_handle()
        {
            return true;
        }
        if self.stops_before_top_level_item(parser) {
            return true;
        }
        self.preserve_enclosing_end
            && parser.at(TokenKind::End)
            && self
                .block_stack
                .iter()
                .copied()
                .any(|kind| is_cleanup_block(kind) || kind == TokenKind::Handle)
            && parser.end_closes_enclosing_declaration()
    }

    fn stops_before_top_level_item(&self, parser: &Parser<'_>) -> bool {
        self.at_line_start
            && self.block_stack.contains(&TokenKind::Handle)
            && parser.at_top_level_item_start()
            && (!parser.at(TokenKind::Handler) || parser.at_handler_declaration_start())
    }

    fn continues_terminated_handle(&self) -> bool {
        match self.previous_kind {
            Some(TokenKind::Handle) => {
                self.handle_candidates
                    .last()
                    .is_some_and(|(started, candidate_depth)| {
                        !started && *candidate_depth == self.block_stack.len()
                    })
            }
            Some(TokenKind::With) => self.continued_handle_after_with == Some(false),
            _ => false,
        }
    }

    fn recover_before_branch(&mut self, parser: &Parser<'_>) {
        if parser.at(TokenKind::Else) {
            recover_cleanup_blocks_before_branch(&mut self.block_stack, TokenKind::If);
            self.block_delimiter_depths.truncate(self.block_stack.len());
        } else if self.delimiter_depth == 0
            && self.at_line_start
            && line_starts_match_arm(&parser.tokens, parser.cursor)
        {
            recover_cleanup_blocks_before_branch(&mut self.block_stack, TokenKind::Match);
            self.block_delimiter_depths.truncate(self.block_stack.len());
        }
    }

    fn push_block(&mut self, kind: TokenKind) {
        self.block_stack.push(kind);
        self.block_delimiter_depths.push(self.delimiter_depth);
    }

    fn close_owned_block(&mut self) {
        if self.block_delimiter_depths.last() == Some(&self.delimiter_depth) {
            self.block_stack.pop();
            self.block_delimiter_depths.pop();
        }
    }

    fn push(&mut self, token: Token, next_kind: Option<TokenKind>) {
        self.end = token.range;
        let token_kind = token.kind;
        let handle_started_expression = token_kind == TokenKind::Handle
            && handle_starts_expression(self.previous_kind, next_kind);
        match token_kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                self.delimiter_depth += 1;
            }
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                self.delimiter_depth = self.delimiter_depth.saturating_sub(1);
            }
            TokenKind::Match | TokenKind::Begin => self.push_block(token_kind),
            TokenKind::Handle if handle_starts_expression(self.previous_kind, next_kind) => {
                self.handle_candidates.push((false, self.block_stack.len()));
            }
            TokenKind::With => {
                self.continued_handle_after_with =
                    self.handle_candidates.pop().map(|(started, _)| started);
            }
            TokenKind::Newline if self.previous_handle_started_expression => {
                if let Some((started, _)) = self.handle_candidates.last_mut() {
                    *started = true;
                    self.push_block(TokenKind::Handle);
                }
            }
            TokenKind::Newline if self.previous_kind == Some(TokenKind::With) => {
                if self.continued_handle_after_with.take() == Some(false) {
                    self.push_block(TokenKind::Handle);
                }
            }
            TokenKind::Newline => {
                if self.delimiter_depth == 0 {
                    let block_depth = self.block_stack.len();
                    self.handle_candidates
                        .retain(|(_, candidate_depth)| *candidate_depth < block_depth);
                    self.continued_handle_after_with = None;
                }
            }
            TokenKind::Defer
                if !self.block_stack.is_empty()
                    && self.at_line_start
                    && next_kind == Some(TokenKind::Newline) =>
            {
                self.push_block(token_kind);
            }
            TokenKind::If if self.previous_kind != Some(TokenKind::Else) => {
                self.push_block(token_kind);
            }
            TokenKind::End if !self.block_stack.is_empty() => {
                self.close_owned_block();
            }
            _ => {}
        }
        if token_kind != TokenKind::Invalid
            && (token_kind != TokenKind::Newline || !self.block_stack.is_empty())
        {
            self.tokens.push(token);
        }
        self.at_line_start = token_kind == TokenKind::Newline;
        self.previous_kind = Some(token_kind);
        self.previous_handle_started_expression = handle_started_expression;
    }

    fn range(&self) -> TextRange {
        self.start.cover(self.end)
    }
}

fn handle_starts_expression(
    previous_kind: Option<TokenKind>,
    next_kind: Option<TokenKind>,
) -> bool {
    !matches!(previous_kind, Some(TokenKind::Dot | TokenKind::DoubleColon))
        && next_kind != Some(TokenKind::DoubleColon)
}

impl<'a> Parser<'a> {
    pub(super) fn parse_written_module_path(
        &mut self,
        context: &'static str,
        allow_hole_segment: bool,
    ) -> (String, Vec<SourceSpan>) {
        let (name, span) =
            self.expect_module_path_segment(context, "module name", allow_hole_segment);
        let mut text = name.unwrap_or_else(|| "<missing>".to_string());
        let mut spans = span.into_iter().collect::<Vec<_>>();
        while self.at(TokenKind::Dot) || self.at(TokenKind::DoubleColon) {
            let delimiter = self.bump();
            if let (Some(segment), span) =
                self.expect_module_path_segment(context, "module name segment", allow_hole_segment)
            {
                text.push_str(&delimiter.text);
                text.push_str(&segment);
                if let Some(span) = span {
                    spans.push(span);
                }
            }
        }
        (text, spans)
    }

    pub(super) fn expect_module_path_segment(
        &mut self,
        context: &'static str,
        expected: &'static str,
        allow_hole_segment: bool,
    ) -> (Option<String>, Option<SourceSpan>) {
        self.expect_name(context, expected, allow_hole_segment)
    }

    pub(super) fn collect_type_paths_until(
        &mut self,
        context: &'static str,
        stop: &[TokenKind],
    ) -> (String, Vec<TypePathSegments>, Vec<VariantRefinementType>) {
        let mut parts = Vec::new();
        let mut tokens = Vec::new();
        let mut nesting = TypeNesting {
            paren: 0,
            bracket: 0,
            brace: 0,
            angle: 0,
        };
        let mut function_type_scopes = Vec::new();
        let mut reported_unmatched_angle = false;
        while !self.at(TokenKind::Eof) {
            let contextual_callsite_type = self.at(TokenKind::Callsite)
                && (self.peek_at(TokenKind::DoubleColon)
                    || parts.is_empty()
                    || tokens
                        .last()
                        .is_some_and(|token: &Token| token.kind == TokenKind::Arrow));
            if self.stops_type_collection(
                context,
                stop,
                contextual_callsite_type,
                nesting,
                &function_type_scopes,
                &mut reported_unmatched_angle,
            ) {
                break;
            }
            let token = self.current().clone();
            update_function_type_scopes(token.kind, nesting, &mut function_type_scopes);
            nesting.update(token.kind);
            prune_function_type_scopes(&mut function_type_scopes, nesting);
            let token = self.bump();
            parts.push(token.text.clone());
            tokens.push(token);
        }
        if nesting.angle > 0 && !reported_unmatched_angle {
            self.report_unmatched_generic_opener(context);
        }
        let refinements = self.variant_refinements_from_tokens(context, &tokens);
        (
            normalize_type_text(parts),
            type_paths_from_tokens(self.source, &tokens),
            refinements,
        )
    }

    fn stops_type_collection(
        &mut self,
        context: &'static str,
        stop: &[TokenKind],
        contextual_callsite_type: bool,
        nesting: TypeNesting,
        function_type_scopes: &[FunctionTypeScope],
        reported_unmatched_angle: &mut bool,
    ) -> bool {
        if !stop.iter().any(|kind| self.at(*kind)) || contextual_callsite_type {
            return false;
        }
        if nesting.is_top_level() {
            return true;
        }
        let unmatched_before_sibling = nesting.angle > 0
            && nesting.paren == 0
            && nesting.bracket == 0
            && nesting.brace == 0
            && self.at(TokenKind::Comma)
            && stop.contains(&TokenKind::Comma)
            && self.comma_precedes_named_type_sibling();
        let unmatched_before_boundary = nesting.angle > 0
            && unmatched_angle_reaches_annotation_boundary(
                self.current().kind,
                nesting.paren,
                nesting.bracket,
                nesting.brace,
            )
            && !effect_clause_belongs_to_nested_function_type(
                self.current().kind,
                nesting,
                function_type_scopes,
            );
        if unmatched_before_sibling || unmatched_before_boundary {
            self.report_unmatched_generic_opener(context);
            *reported_unmatched_angle = true;
            return true;
        }
        false
    }

    fn report_unmatched_generic_opener(&mut self, context: &'static str) {
        self.error_current(
            "parse.variant_refinement_type",
            "generic type arguments are missing a closing `>`",
            context,
            vec![">"],
            RecoveryStrategy::InsertToken,
            Some(">"),
        );
    }

    fn comma_precedes_named_type_sibling(&self) -> bool {
        self.peek_kind(1)
            .is_some_and(|kind| is_contextual_identifier(kind) || kind == TokenKind::Hole)
            && self.peek_kind(2) == Some(TokenKind::Colon)
    }

    pub(super) fn collect_return_type_until(
        &mut self,
        context: &'static str,
        stop: &[TokenKind],
    ) -> (String, Vec<TypePathSegments>, Vec<VariantRefinementType>) {
        let (mut ty, paths, refinements) = self.collect_type_paths_until(context, stop);
        if return_type_can_take_effects(&ty)
            && self.at(TokenKind::Effects)
            && (self.after_effect_clause_is(TokenKind::Effects)
                || self.after_effect_clause_is(TokenKind::Callsite)
                || self.after_effect_clause_is(TokenKind::Newline)
                || self.after_effect_clause_is(TokenKind::Eof))
        {
            let effects = self.collect_effect_clause_text();
            if !effects.is_empty() {
                ty.push(' ');
                ty.push_str(&effects);
            }
        }
        (ty, paths, refinements)
    }

    pub(super) fn after_effect_clause_is(&self, expected: TokenKind) -> bool {
        if !self.at(TokenKind::Effects) {
            return false;
        }
        let mut cursor = self.cursor + 1;
        if !self
            .tokens
            .get(cursor)
            .is_some_and(|token| token.kind == TokenKind::LBracket)
        {
            return false;
        }
        cursor += 1;
        let mut depth = 1usize;
        while let Some(token) = self.tokens.get(cursor) {
            match token.kind {
                TokenKind::LBracket => depth += 1,
                TokenKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return self
                            .tokens
                            .get(cursor + 1)
                            .is_some_and(|next| next.kind == expected);
                    }
                }
                _ => {}
            }
            cursor += 1;
        }
        false
    }

    pub(super) fn collect_effect_clause_text(&mut self) -> String {
        let mut parts = Vec::new();
        if !self.at(TokenKind::Effects) {
            return String::new();
        }
        parts.push(self.bump().text);
        if !self.at(TokenKind::LBracket) {
            return normalize_collected_text(parts);
        }
        let mut depth = 0usize;
        while !self.at(TokenKind::Eof) {
            match self.current().kind {
                TokenKind::LBracket => depth += 1,
                TokenKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    parts.push(self.bump().text);
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                _ => {}
            }
            parts.push(self.bump().text);
        }
        normalize_collected_text(parts)
    }

    pub(super) fn collect_until_newline(&mut self) -> (String, Vec<Token>, TextRange) {
        let (parts, tokens, start, mut end) = self.collect_line_parts_and_tokens();
        if self.at(TokenKind::Newline) {
            end = self.bump().range;
        }
        (
            parts
                .join(" ")
                .replace(" :: ", "::")
                .replace(" (", "(")
                .replace("( ", "(")
                .replace(" )", ")")
                .replace(" . ", ".")
                .replace("[ ", "[")
                .replace(" ]", "]")
                .replace(" ,", ","),
            tokens,
            start.cover(end),
        )
    }

    pub(super) fn collect_line_parts_and_tokens(
        &mut self,
    ) -> (Vec<String>, Vec<Token>, TextRange, TextRange) {
        let start = self.current().range;
        let mut end = start;
        let mut parts = Vec::new();
        let mut tokens = Vec::new();
        while !self.at(TokenKind::Newline) && !self.at(TokenKind::Eof) {
            let token = self.bump();
            end = token.range;
            parts.push(token.text.clone());
            tokens.push(token);
        }
        (parts, tokens, start, end)
    }

    pub(super) fn parse_expr_for_body_line(&mut self, context: &'static str) -> (Expr, TextRange) {
        self.parse_expr_until_newline(context)
    }

    pub(super) fn parse_let_pattern(&mut self) -> Pattern {
        let start = self.current().range;
        let mut tokens = Vec::new();
        let mut depth = 0usize;
        while !self.at(TokenKind::Eof) && !self.at(TokenKind::Newline) {
            if depth == 0 && (self.at(TokenKind::Colon) || self.at(TokenKind::Equal)) {
                break;
            }
            let token = self.bump();
            match token.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            tokens.push(token);
        }

        if tokens.is_empty() {
            self.error_current(
                "parse.expected_pattern",
                "expected let pattern",
                "let_statement",
                vec!["pattern"],
                RecoveryStrategy::InsertToken,
                Some("="),
            );
            return Pattern {
                kind: PatternKind::Wildcard,
                span: self.source.span(start),
            };
        }

        let (pattern, diagnostics) = ExprParser::new(
            self.source,
            "let_statement",
            &tokens,
            &self.float_literals,
            &mut self.grouping_open_by_close,
        )
        .parse_pattern_only();
        self.diagnostics.extend(diagnostics);
        pattern
    }

    pub(super) fn parse_expr_until_newline(&mut self, context: &'static str) -> (Expr, TextRange) {
        let mut collector = ExpressionLineCollector::new(
            self.current().range,
            context != "module_value_declaration",
        );
        while !self.at(TokenKind::Eof) {
            // An unclosed short operand must not absorb the next declaration.
            // Local lets are still owned by explicit expression blocks.
            if context == "defer_statement" && collector.at_line_start {
                if !self.at(TokenKind::Let)
                    && self.at_top_level_item_start()
                    && (!self.at(TokenKind::Handler) || self.at_handler_declaration_start())
                {
                    self.recovering_to_top_level_item = true;
                    break;
                }
                if self.at(TokenKind::End) && self.end_closes_enclosing_declaration() {
                    break;
                }
            }
            if collector.stops_before(self) {
                if collector.stops_before_top_level_item(self) {
                    self.recovering_to_top_level_item = true;
                }
                break;
            }
            collector.recover_before_branch(self);
            let token = self.bump();
            if token.kind == TokenKind::Invalid {
                self.diagnostics.push(invalid_expression_token_diagnostic(
                    self.source,
                    &token,
                    context,
                    "newline",
                ));
            }
            let next_kind = self.tokens.get(self.cursor).map(|token| token.kind);
            collector.push(token, next_kind);
        }
        if self.at(TokenKind::Newline) {
            collector.end = self.bump().range;
        }

        let recovery_end = collector.range().end;
        let (expr, diagnostics) = ExprParser::new(
            self.source,
            context,
            &collector.tokens,
            &self.float_literals,
            &mut self.grouping_open_by_close,
        )
        .with_cleanup_depth(self.cleanup_depth)
        .with_recovery_end(recovery_end)
        .parse();
        self.diagnostics.extend(diagnostics);
        (expr, collector.range())
    }
    fn variant_refinements_from_tokens(
        &mut self,
        context: &'static str,
        tokens: &[Token],
    ) -> Vec<VariantRefinementType> {
        let (refinements, consumed_pipes) = build_variant_refinements(self.source, tokens);
        for (index, token) in tokens.iter().enumerate() {
            if token.kind == TokenKind::Pipe && !consumed_pipes[index] {
                self.error_at_token(
                    token,
                    DiagnosticRequest {
                        id: "parse.variant_refinement_type",
                        message: "`|` must join complete ADT variant refinement alternatives"
                            .to_string(),
                        parser_context: context,
                        expected: vec!["NamedAdtType::Variant"],
                        strategy: RecoveryStrategy::SkipToken,
                        anchor: Some("type annotation"),
                        repair_candidates: Vec::new(),
                    },
                );
            }
        }
        for (index, message) in malformed_refinement_syntax(tokens) {
            self.error_at_token(
                &tokens[index],
                DiagnosticRequest {
                    id: "parse.variant_refinement_type",
                    message: message.to_string(),
                    parser_context: context,
                    expected: vec!["NamedAdtType::Variant"],
                    strategy: RecoveryStrategy::InsertToken,
                    anchor: Some("type annotation"),
                    repair_candidates: Vec::new(),
                },
            );
        }

        refinements
    }
}

fn unmatched_angle_reaches_annotation_boundary(
    boundary: TokenKind,
    paren_depth: usize,
    bracket_depth: usize,
    brace_depth: usize,
) -> bool {
    match boundary {
        TokenKind::Comma => false,
        TokenKind::RParen => paren_depth == 0,
        TokenKind::RBracket => bracket_depth == 0,
        TokenKind::RBrace => brace_depth == 0,
        _ => paren_depth == 0 && bracket_depth == 0 && brace_depth == 0,
    }
}

fn effect_clause_belongs_to_nested_function_type(
    boundary: TokenKind,
    nesting: TypeNesting,
    function_type_scopes: &[FunctionTypeScope],
) -> bool {
    boundary == TokenKind::Effects
        && nesting.angle > 0
        && function_type_scopes
            .last()
            .is_some_and(|scope| scope.nesting == nesting && scope.started_returns > 0)
}

fn update_function_type_scopes(
    token: TokenKind,
    nesting: TypeNesting,
    scopes: &mut Vec<FunctionTypeScope>,
) {
    record_function_type_scope_work(1);
    match token {
        TokenKind::Comma => {
            if scopes.last().is_some_and(|scope| scope.nesting == nesting) {
                scopes.pop();
            }
        }
        TokenKind::Fn => {
            if let Some(scope) = scopes.last_mut().filter(|scope| scope.nesting == nesting) {
                scope.unstarted_returns += 1;
            } else {
                scopes.push(FunctionTypeScope {
                    nesting,
                    unstarted_returns: 1,
                    started_returns: 0,
                });
            }
        }
        TokenKind::Arrow => {
            if let Some(scope) = scopes
                .last_mut()
                .filter(|scope| scope.nesting == nesting && scope.unstarted_returns > 0)
            {
                scope.unstarted_returns -= 1;
                scope.started_returns += 1;
            }
        }
        TokenKind::Effects => {
            if let Some(scope) = scopes
                .last_mut()
                .filter(|scope| scope.nesting == nesting && scope.started_returns > 0)
            {
                scope.started_returns -= 1;
                if scope.started_returns == 0 && scope.unstarted_returns == 0 {
                    scopes.pop();
                }
            }
        }
        _ => {}
    }
}

fn prune_function_type_scopes(scopes: &mut Vec<FunctionTypeScope>, nesting: TypeNesting) {
    while scopes.last().is_some_and(|scope| {
        scope.nesting.paren > nesting.paren
            || scope.nesting.bracket > nesting.bracket
            || scope.nesting.brace > nesting.brace
            || scope.nesting.angle > nesting.angle
    }) {
        record_function_type_scope_work(1);
        scopes.pop();
    }
}
