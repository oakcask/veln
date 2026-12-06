use std::cell::Cell;
use std::collections::HashMap;

use veln_literals::parse_integer_literal;
use veln_source::{SourceFile, SourceSpan, TextRange};

use crate::tree::build_lossless_root;
use crate::{
    AdrLiteAnchor, AdrLiteRecord, BinaryOp, BodyLine, ContractClause, ContractKind, DeferForm,
    DictEntry, EffectBinder, EffectDecl, EffectOperationDecl, Expr, ExprKind, FunctionDecl,
    FunctionKind, HandleBody, HandlerDecl, HandlerEntry, HandlerOperationClauseDecl, IfBranch,
    MatchArm, ModuleDecl, ModuleValueDecl, Param, Pattern, PatternField, PatternKind,
    PredicateRemainder, PrefixOp, PublicAliasDecl, PublicAliasKind, RecordField, RecordFieldPath,
    SatisfyClause, SchemaDecl, SchemaField, SchemaFieldWhereClause, SchemaFormatClause,
    SchemaValidationClause, SyntaxItem, SyntaxTree, Token, TokenKind, TypeBinder, TypeDecl,
    TypePathSegments, TypeVariantDecl, TypeVariantField, TypeVariantFieldDelimiter, UseAlias,
    UseDecl, UsePackage, VariantRefinementAlternative, VariantRefinementType,
    VariantRefinementTypeArgument, Visibility, lex,
};

mod adr_lite;
mod body_and_types;
mod contract_predicates;
mod declarations;
mod diagnostics_and_tokens;
mod expression_aggregates;
mod expression_control;
mod expression_core;
mod expression_names;
mod expression_patterns;
mod expression_primaries;
mod float_literal_diagnostics;
mod function_binders;
mod functions_and_imports;
mod generic_type_syntax;
mod integer_literal_diagnostics;
mod module_value_suffix;
mod module_values;
mod parameters;
mod schemas;
mod type_argument_lists;
mod type_paths;
mod variant_refinement_diagnostics;
mod variant_refinements;

use adr_lite::collect_adr_lite_records;
use float_literal_diagnostics::{float_literal_diagnostics, validated_float_literals};
use integer_literal_diagnostics::integer_literal_diagnostics;
use module_value_suffix::{
    ModuleValueSuffixClassifier, ModuleValueSuffixEvidence, is_module_value_name,
    module_value_initializer_cursor,
};
use type_argument_lists::TypeArgumentListState;
use type_paths::type_paths_from_tokens;
pub(crate) const MAX_CLEANUP_NESTING: usize = 128;
const LOWERCASE_VARIANT_REFINEMENT_MESSAGE: &str =
    "variant refinement final segment must start with an ASCII uppercase letter";

#[cfg(test)]
thread_local! {
    static MATCH_ARM_LOOKAHEAD_TOKEN_VISITS: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static REFINEMENT_GROUPING_CANDIDATE_LOOKUPS: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static REFINEMENT_ARGUMENT_TOKEN_COPIES: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static REFINEMENT_BOUNDARY_COVERAGE_WORK: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static FUNCTION_TYPE_SCOPE_WORK: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static CLEANUP_BOUNDARY_CLASSIFIER_WORK: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
}

#[cfg(test)]
pub(crate) fn reset_match_arm_lookahead_token_visits() {
    MATCH_ARM_LOOKAHEAD_TOKEN_VISITS.set(0);
}

#[cfg(test)]
pub(crate) fn match_arm_lookahead_token_visits() -> usize {
    MATCH_ARM_LOOKAHEAD_TOKEN_VISITS.get()
}

#[cfg(test)]
pub(crate) fn reset_refinement_grouping_candidate_lookups() {
    REFINEMENT_GROUPING_CANDIDATE_LOOKUPS.set(0);
}

#[cfg(test)]
pub(crate) fn refinement_grouping_candidate_lookups() -> usize {
    REFINEMENT_GROUPING_CANDIDATE_LOOKUPS.get()
}

#[cfg(test)]
fn record_refinement_grouping_candidate_lookup() {
    REFINEMENT_GROUPING_CANDIDATE_LOOKUPS.set(
        REFINEMENT_GROUPING_CANDIDATE_LOOKUPS
            .get()
            .saturating_add(1),
    );
}

#[cfg(test)]
pub(crate) fn reset_refinement_argument_token_copies() {
    REFINEMENT_ARGUMENT_TOKEN_COPIES.set(0);
}

#[cfg(test)]
pub(crate) fn refinement_argument_token_copies() -> usize {
    REFINEMENT_ARGUMENT_TOKEN_COPIES.get()
}

#[cfg(test)]
fn record_refinement_argument_token_copies(count: usize) {
    REFINEMENT_ARGUMENT_TOKEN_COPIES
        .set(REFINEMENT_ARGUMENT_TOKEN_COPIES.get().saturating_add(count));
}

#[cfg(test)]
pub(crate) fn reset_refinement_boundary_coverage_work() {
    REFINEMENT_BOUNDARY_COVERAGE_WORK.set(0);
}

#[cfg(test)]
pub(crate) fn refinement_boundary_coverage_work() -> usize {
    REFINEMENT_BOUNDARY_COVERAGE_WORK.get()
}

#[cfg(test)]
fn record_refinement_boundary_coverage_work(count: usize) {
    REFINEMENT_BOUNDARY_COVERAGE_WORK.set(
        REFINEMENT_BOUNDARY_COVERAGE_WORK
            .get()
            .saturating_add(count),
    );
}

#[cfg(test)]
pub(crate) fn reset_function_type_scope_work() {
    FUNCTION_TYPE_SCOPE_WORK.set(0);
}

#[cfg(test)]
pub(crate) fn function_type_scope_work() -> usize {
    FUNCTION_TYPE_SCOPE_WORK.get()
}

#[cfg(test)]
fn record_function_type_scope_work(count: usize) {
    FUNCTION_TYPE_SCOPE_WORK.set(FUNCTION_TYPE_SCOPE_WORK.get().saturating_add(count));
}

#[cfg(test)]
pub(crate) fn reset_cleanup_boundary_classifier_work() {
    CLEANUP_BOUNDARY_CLASSIFIER_WORK.set(0);
}

#[cfg(test)]
pub(crate) fn cleanup_boundary_classifier_work() -> usize {
    CLEANUP_BOUNDARY_CLASSIFIER_WORK.get()
}

#[cfg(test)]
fn record_cleanup_boundary_classifier_work() {
    CLEANUP_BOUNDARY_CLASSIFIER_WORK.set(CLEANUP_BOUNDARY_CLASSIFIER_WORK.get().saturating_add(1));
}

#[cfg(not(test))]
fn record_cleanup_boundary_classifier_work() {}

#[cfg(not(test))]
fn record_function_type_scope_work(_count: usize) {}

fn is_contextual_identifier(kind: TokenKind) -> bool {
    kind.is_contextual_identifier()
}

fn binary_operator(kind: TokenKind, allow_pipeline: bool) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::PipeGreater if allow_pipeline => Some((BinaryOp::PipeGreater, 1, 2)),
        TokenKind::Or => Some((BinaryOp::Or, 3, 4)),
        TokenKind::And => Some((BinaryOp::And, 5, 6)),
        TokenKind::Pipe => Some((BinaryOp::BitwiseOr, 7, 8)),
        TokenKind::Caret => Some((BinaryOp::BitwiseXor, 9, 10)),
        TokenKind::Ampersand => Some((BinaryOp::BitwiseAnd, 11, 12)),
        TokenKind::EqualEqual => Some((BinaryOp::Equal, 13, 14)),
        TokenKind::BangEqual => Some((BinaryOp::NotEqual, 13, 14)),
        TokenKind::Less => Some((BinaryOp::Less, 15, 16)),
        TokenKind::LessEqual => Some((BinaryOp::LessEqual, 15, 16)),
        TokenKind::Greater => Some((BinaryOp::Greater, 15, 16)),
        TokenKind::GreaterEqual => Some((BinaryOp::GreaterEqual, 15, 16)),
        TokenKind::ShiftLeft => Some((BinaryOp::ShiftLeft, 17, 18)),
        TokenKind::ShiftRight => Some((BinaryOp::ShiftRight, 17, 18)),
        TokenKind::ShiftRightLogical => Some((BinaryOp::ShiftRightLogical, 17, 18)),
        TokenKind::Plus => Some((BinaryOp::Add, 19, 20)),
        TokenKind::Minus => Some((BinaryOp::Subtract, 19, 20)),
        TokenKind::Star => Some((BinaryOp::Multiply, 21, 22)),
        TokenKind::Slash => Some((BinaryOp::Divide, 21, 22)),
        TokenKind::Percent => Some((BinaryOp::Remainder, 21, 22)),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct ParseOutput {
    pub tree: SyntaxTree,
    pub diagnostics: Vec<ParseDiagnostic>,
}

#[derive(Clone, Debug)]
pub struct ParseDiagnostic {
    pub id: &'static str,
    pub message: String,
    pub span: Option<SourceSpan>,
    pub parser_context: &'static str,
    pub unexpected: UnexpectedToken,
    pub expected: Vec<&'static str>,
    pub recovery: Recovery,
    pub repair_candidates: Vec<ParseRepairCandidate>,
}

impl ParseDiagnostic {
    pub fn allows_semantic_analysis(&self) -> bool {
        (self.parser_context == "use_declaration")
            || (self.id == "parse.variant_refinement_type"
                && self.message == LOWERCASE_VARIANT_REFINEMENT_MESSAGE
                && self
                    .unexpected
                    .text
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_lowercase))
    }
}

#[derive(Clone, Debug)]
pub struct ParseRepairCandidate {
    pub candidate_id: String,
    pub name: String,
    pub application_policy: String,
    pub application_status: String,
    pub edit_summary: String,
    pub edits: Vec<ParseRepairEdit>,
}

#[derive(Clone, Debug)]
pub struct ParseRepairEdit {
    pub span: SourceSpan,
    pub replacement: String,
}

#[derive(Clone, Debug)]
pub struct UnexpectedToken {
    pub kind: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Recovery {
    pub strategy: RecoveryStrategy,
    pub anchor: Option<String>,
    pub dropped_token_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryStrategy {
    None,
    SkipToken,
    InsertToken,
    CloseBlock,
    SynchronizeToAnchor,
}

struct DiagnosticRequest {
    id: &'static str,
    message: String,
    parser_context: &'static str,
    expected: Vec<&'static str>,
    strategy: RecoveryStrategy,
    anchor: Option<&'static str>,
    repair_candidates: Vec<ParseRepairCandidate>,
}

fn diagnostic_at_token(
    source: &SourceFile,
    token: &Token,
    request: DiagnosticRequest,
) -> ParseDiagnostic {
    ParseDiagnostic {
        id: request.id,
        message: request.message,
        span: Some(source.span(token.range)),
        parser_context: request.parser_context,
        unexpected: UnexpectedToken {
            kind: token.kind.label().to_string(),
            text: token.text.clone(),
        },
        expected: request.expected,
        recovery: Recovery {
            strategy: request.strategy,
            anchor: request.anchor.map(str::to_string),
            dropped_token_count: 0,
        },
        repair_candidates: request.repair_candidates,
    }
}

fn invalid_expression_token_diagnostic(
    source: &SourceFile,
    token: &Token,
    parser_context: &'static str,
    recovery_anchor: &'static str,
) -> ParseDiagnostic {
    ParseDiagnostic {
        id: "parse.invalid_token",
        message: "invalid token in expression".to_string(),
        span: Some(source.span(token.range)),
        parser_context,
        unexpected: UnexpectedToken {
            kind: token.kind.label().to_string(),
            text: token.text.clone(),
        },
        expected: vec!["expression"],
        recovery: Recovery {
            strategy: RecoveryStrategy::SkipToken,
            anchor: Some(recovery_anchor.to_string()),
            dropped_token_count: 1,
        },
        repair_candidates: Vec::new(),
    }
}

impl RecoveryStrategy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::SkipToken => "skip_token",
            Self::InsertToken => "insert_token",
            Self::CloseBlock => "close_block",
            Self::SynchronizeToAnchor => "synchronize_to_anchor",
        }
    }
}
pub fn parse(source: &SourceFile) -> ParseOutput {
    let lexed = lex(source);
    Parser::new(source, lexed.tokens).parse()
}

pub fn bare_expression_bool_literal(segments: &[String]) -> Option<bool> {
    match segments {
        [segment] if segment == crate::TRUE_LITERAL => Some(true),
        [segment] if segment == crate::FALSE_LITERAL => Some(false),
        _ => None,
    }
}

struct Parser<'a> {
    source: &'a SourceFile,
    tokens: Vec<Token>,
    lossless_tokens: Vec<Token>,
    cursor: usize,
    cleanup_depth: usize,
    recovering_to_top_level_item: bool,
    top_level_boundary_cache: Cell<Option<(usize, bool)>>,
    module_value_suffixes: ModuleValueSuffixClassifier,
    grouping_open_by_close: std::collections::BTreeMap<usize, usize>,
    diagnostics: Vec<ParseDiagnostic>,
    float_literals:
        std::collections::HashMap<(usize, usize), Result<u64, veln_literals::FloatLiteralError>>,
}

struct FunctionHeader {
    visibility: Visibility,
    name: Option<String>,
    name_span: Option<SourceSpan>,
    type_binders: Vec<crate::TypeBinder>,
    effect_binder: Option<EffectBinder>,
    params: Vec<Param>,
    abandoned_at_binder_boundary: bool,
}

struct FunctionReturn {
    binding: Option<crate::ResultBinding>,
    ty: Option<String>,
    ty_span: Option<SourceSpan>,
    ty_paths: Vec<TypePathSegments>,
    ty_refinements: Vec<VariantRefinementType>,
    effects: Option<Vec<String>>,
    effect_spans: Option<Vec<SourceSpan>>,
    effects_recovered: bool,
    callsite: Option<SourceSpan>,
}

struct FunctionReturnType {
    binding: Option<crate::ResultBinding>,
    ty: Option<String>,
    span: Option<SourceSpan>,
    paths: Vec<TypePathSegments>,
    refinements: Vec<VariantRefinementType>,
}

struct HandlerHeader {
    visibility: Visibility,
    start: TextRange,
    name: Option<String>,
    params: Vec<Param>,
    effect: HandlerEffect,
}

struct HandlerEffect {
    path: Vec<String>,
    span: SourceSpan,
    recovered: bool,
    effects: Option<Vec<String>>,
    effect_spans: Option<Vec<SourceSpan>>,
    effects_recovered: bool,
}

struct HandlerBody {
    operation_clauses: Vec<HandlerOperationClauseDecl>,
    end: TextRange,
    end_present: bool,
}

#[derive(Default)]
struct SchemaBody {
    format: Option<SchemaFormatClause>,
    fields: Vec<SchemaField>,
    validations: Vec<SchemaValidationClause>,
    end_present: bool,
}

struct ExprParser<'a> {
    source: &'a SourceFile,
    context: &'static str,
    tokens: &'a [Token],
    cursor: usize,
    recovery_end: Option<usize>,
    cleanup_depth: usize,
    control_blocks: Vec<TokenKind>,
    diagnostics: Vec<ParseDiagnostic>,
    float_literals: &'a HashMap<(usize, usize), Result<u64, veln_literals::FloatLiteralError>>,
    grouping_open_by_close: &'a mut std::collections::BTreeMap<usize, usize>,
}

fn is_cleanup_block(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Begin | TokenKind::Defer | TokenKind::Handle
    )
}

fn recover_cleanup_blocks_before_branch(blocks: &mut Vec<TokenKind>, owner: TokenKind) {
    let Some(owner_index) = blocks.iter().rposition(|kind| *kind == owner) else {
        return;
    };
    if blocks[owner_index + 1..]
        .iter()
        .copied()
        .any(is_cleanup_block)
    {
        blocks.truncate(owner_index + 1);
    }
}

pub(crate) fn line_starts_match_arm(tokens: &[Token], cursor: usize) -> bool {
    let Some(first) = tokens.get(cursor) else {
        return false;
    };
    if !matches!(
        first.kind,
        TokenKind::Underscore
            | TokenKind::String
            | TokenKind::Int
            | TokenKind::MalformedInt
            | TokenKind::Float
            | TokenKind::LParen
            | TokenKind::LBrace
            | TokenKind::Ident
            | TokenKind::Callsite
            | TokenKind::Hole
    ) {
        return false;
    }

    let mut delimiter_depth = 0usize;
    let mut saw_satisfy_suffix = false;
    for token in &tokens[cursor..] {
        #[cfg(test)]
        MATCH_ARM_LOOKAHEAD_TOKEN_VISITS
            .set(MATCH_ARM_LOOKAHEAD_TOKEN_VISITS.get().saturating_add(1));
        match token.kind {
            TokenKind::Newline | TokenKind::Eof if delimiter_depth == 0 => return false,
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => delimiter_depth += 1,
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                delimiter_depth = delimiter_depth.saturating_sub(1);
            }
            TokenKind::FatArrow if delimiter_depth == 0 => return !saw_satisfy_suffix,
            TokenKind::Ident
                if delimiter_depth == 0
                    && token.text == crate::SATISFY_MARKER
                    && token.range != first.range =>
            {
                saw_satisfy_suffix = true;
            }
            _ => {}
        }
    }
    false
}

struct ContractPredicateParser<'a> {
    source: &'a SourceFile,
    context: &'static str,
    diagnostic_id: &'static str,
    tokens: &'a [Token],
    token_text_ranges: Vec<std::ops::Range<usize>>,
    allow_remainder: bool,
    cursor: usize,
    diagnostics: Vec<ParseDiagnostic>,
    perform_effect_spans: Vec<SourceSpan>,
    remainder_spans: Vec<PredicateRemainder>,
    float_literals: &'a std::collections::HashMap<
        (usize, usize),
        Result<u64, veln_literals::FloatLiteralError>,
    >,
}

struct ContractPredicateOutput {
    diagnostics: Vec<ParseDiagnostic>,
    perform_effect_spans: Vec<SourceSpan>,
    remainder_spans: Vec<PredicateRemainder>,
    predicate_tokens: Vec<crate::PredicateTokenSpan>,
}

trait TokenCursor {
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

fn lhs_range(expr: &Expr) -> TextRange {
    TextRange::new(expr.span.start.offset, expr.span.end.offset)
}

fn pattern_range(pattern: &Pattern) -> TextRange {
    TextRange::new(pattern.span.start.offset, pattern.span.end.offset)
}

fn return_type_can_take_effects(ty: &str) -> bool {
    ty.trim_start().starts_with("fn")
}

fn normalize_collected_text(parts: Vec<String>) -> String {
    parts
        .join(" ")
        .replace(" :: ", "::")
        .replace(" (", "(")
        .replace("( ", "(")
        .replace("->(", "-> (")
        .replace(" )", ")")
        .replace(" . ", ".")
        .replace("[ ", "[")
        .replace(" ]", "]")
        .replace(" ,", ",")
        .replace(" ; ", "; ")
        .replace(" ;", ";")
        .replace(";  ", "; ")
}

fn is_byte_view_multiple_predicate_text(text: &str) -> bool {
    let Some(divisor) = text
        .trim()
        .strip_prefix("payload_count multiple of ")
        .map(str::trim)
    else {
        return false;
    };
    if divisor.is_empty() || divisor.contains(char::is_whitespace) {
        return false;
    }
    if parse_integer_literal(divisor).is_ok() {
        return true;
    }
    is_schema_where_identifier(divisor)
}

fn is_schema_where_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn closing_angle_count(kind: TokenKind) -> usize {
    match kind {
        TokenKind::Greater => 1,
        TokenKind::ShiftRight => 2,
        TokenKind::ShiftRightLogical => 3,
        _ => 0,
    }
}

fn normalize_type_text(parts: Vec<String>) -> String {
    normalize_collected_text(parts)
        .replace(" <", "<")
        .replace("< ", "<")
        .replace(" >", ">")
}

fn schema_repeated_field_type_missing_semicolon(text: &str) -> bool {
    let text = text.trim();
    let Some(inner) = text
        .strip_prefix('[')
        .and_then(|text| text.strip_suffix(']'))
    else {
        return false;
    };
    !contains_top_level_semicolon(inner)
}

fn contains_top_level_semicolon(text: &str) -> bool {
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

fn unquote_string_token(text: &str) -> String {
    text.strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(text)
        .to_string()
}
