use super::*;

pub(super) trait TokenCursor {
    fn token_slice(&self) -> &[Token];
    fn cursor_index(&self) -> usize;
    fn cursor_index_mut(&mut self) -> &mut usize;
    fn source_file(&self) -> &SourceFile;
    fn diagnostics_mut(&mut self) -> &mut Vec<ParseDiagnostic>;

    fn holds_at_eof(&self) -> bool;

    fn eat(&mut self, kind: TokenKind) -> Option<Token> {
        self.at(kind).then(|| self.bump())
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.token_slice()
            .get(self.cursor_index())
            .is_some_and(|token| token.kind == kind)
    }

    fn peek_kind(&self, offset: usize) -> Option<TokenKind> {
        self.token_slice()
            .get(self.cursor_index() + offset)
            .map(|token| token.kind)
    }

    fn at_ident_text(&self, text: &str) -> bool {
        self.token_slice()
            .get(self.cursor_index())
            .is_some_and(|token| token.kind == TokenKind::Ident && token.text == text)
    }

    fn current(&self) -> &Token {
        &self.token_slice()[self.cursor_index()]
    }

    fn previous(&self) -> Option<&Token> {
        self.cursor_index()
            .checked_sub(1)
            .and_then(|index| self.token_slice().get(index))
    }

    fn is_at_end(&self) -> bool {
        self.cursor_index() >= self.token_slice().len()
    }

    fn skip_cleanup_region(&mut self, fallback: TextRange) -> TextRange {
        let mut depth = 1usize;
        let mut end = fallback;
        let mut previous_kind = None;
        let mut at_line_start = true;
        let mut delimiter_depth = 0usize;
        while !self.is_at_end() && (!self.holds_at_eof() || !self.at(TokenKind::Eof)) {
            let token = self.bump();
            let kind = token.kind;
            match kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    delimiter_depth += 1;
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    delimiter_depth = delimiter_depth.saturating_sub(1);
                }
                TokenKind::Match | TokenKind::Begin => depth += 1,
                TokenKind::Handle
                    if at_line_start && delimiter_depth == 0 && self.at(TokenKind::Newline) =>
                {
                    depth += 1;
                }
                TokenKind::Defer
                    if at_line_start && delimiter_depth == 0 && self.at(TokenKind::Newline) =>
                {
                    depth += 1;
                }
                TokenKind::If if previous_kind != Some(TokenKind::Else) => depth += 1,
                TokenKind::End => {
                    depth -= 1;
                    if depth == 0 {
                        return token.range;
                    }
                }
                _ => {}
            }
            at_line_start = kind == TokenKind::Newline;
            previous_kind = Some(kind);
            end = token.range;
        }
        end
    }

    fn eat_newlines(&mut self) {
        while self.at(TokenKind::Newline) {
            self.bump();
        }
    }

    fn bump(&mut self) -> Token {
        let token = self.current().clone();
        if !self.holds_at_eof() || token.kind != TokenKind::Eof {
            *self.cursor_index_mut() += 1;
        }
        token
    }

    fn error_at_token(&mut self, token: &Token, request: DiagnosticRequest) {
        let diagnostic = diagnostic_at_token(self.source_file(), token, request);
        self.diagnostics_mut().push(diagnostic);
    }
}

macro_rules! impl_token_cursor {
    ($parser:ident, $holds_at_eof:literal) => {
        impl TokenCursor for $parser<'_> {
            fn token_slice(&self) -> &[Token] {
                self.tokens.as_ref()
            }

            fn cursor_index(&self) -> usize {
                self.cursor
            }

            fn cursor_index_mut(&mut self) -> &mut usize {
                &mut self.cursor
            }

            fn source_file(&self) -> &SourceFile {
                self.source
            }

            fn diagnostics_mut(&mut self) -> &mut Vec<ParseDiagnostic> {
                &mut self.diagnostics
            }

            fn holds_at_eof(&self) -> bool {
                $holds_at_eof
            }
        }
    };
}

impl_token_cursor!(Parser, true);
impl_token_cursor!(ExprParser, false);
impl_token_cursor!(ContractPredicateParser, false);
