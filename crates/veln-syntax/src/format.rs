use crate::{
    BinaryOp, BodyLine, ContractKind, Expr, ExprKind, FunctionDecl, FunctionKind, HandleBody,
    HandlerDecl, HandlerEntry, PrefixOp, SchemaDecl, SchemaValidationClause, SyntaxItem,
    SyntaxTree, TokenKind, TypeDecl, TypeVariantDecl, TypeVariantFieldDelimiter, Visibility,
};
use veln_literals::parse_integer_literal;

mod cleanup;
mod commented_match_rewrite;
mod conditionals;

use commented_match_rewrite::tree_has_commented_match_rewrite;
mod declarations;
mod expressions;
mod match_formatting;
mod patterns;
mod source_layout;
mod structured_type_text;
mod type_text;

pub use declarations::format_tree;
pub use type_text::canonical_type_text;

use expressions::format_expr_at_indent_with_comments;
use match_formatting::{bool_match_rewrite, literal_match_rewrite};
use source_layout::*;
pub(crate) use structured_type_text::canonical_structured_type_text;
use structured_type_text::prepare_structured_type_text;
use type_text::{canonical_predicate_text, canonical_schema_field_type_text};

#[cfg(test)]
thread_local! {
    static COMMENTED_BLOCK_VALIDATION: std::cell::Cell<(usize, usize)> = const {
        std::cell::Cell::new((0, 0))
    };
    static COMMENT_RANGE_QUERIES: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static COMMENT_RANGE_KEYS_INSPECTED: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static BEFORE_COMMENT_QUERIES: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static BEFORE_COMMENT_KEYS_INSPECTED: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static TRAILING_COMMENT_ENTRIES_INSPECTED: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    static MIXED_HANDLE_CHAIN_CANDIDATES: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
}

#[cfg(test)]
pub(crate) fn reset_comment_range_queries() {
    COMMENT_RANGE_QUERIES.set(0);
    COMMENT_RANGE_KEYS_INSPECTED.set(0);
}

#[cfg(test)]
pub(crate) fn reset_trailing_comment_entries_inspected() {
    TRAILING_COMMENT_ENTRIES_INSPECTED.set(0);
}

#[cfg(test)]
pub(crate) fn trailing_comment_entries_inspected() -> usize {
    TRAILING_COMMENT_ENTRIES_INSPECTED.get()
}

#[cfg(test)]
pub(crate) fn comment_range_queries() -> usize {
    COMMENT_RANGE_QUERIES.get()
}

#[cfg(test)]
pub(crate) fn comment_range_keys_inspected() -> usize {
    COMMENT_RANGE_KEYS_INSPECTED.get()
}

#[cfg(test)]
fn record_comment_range_query() {
    COMMENT_RANGE_QUERIES.set(COMMENT_RANGE_QUERIES.get().saturating_add(1));
}

#[cfg(test)]
fn record_comment_range_key_inspected() {
    COMMENT_RANGE_KEYS_INSPECTED.set(COMMENT_RANGE_KEYS_INSPECTED.get().saturating_add(1));
}

#[cfg(test)]
fn record_trailing_comment_entries_inspected(count: usize) {
    TRAILING_COMMENT_ENTRIES_INSPECTED.set(
        TRAILING_COMMENT_ENTRIES_INSPECTED
            .get()
            .saturating_add(count),
    );
}

#[cfg(test)]
pub(crate) fn reset_mixed_handle_chain_candidates() {
    MIXED_HANDLE_CHAIN_CANDIDATES.set(0);
}

#[cfg(test)]
pub(crate) fn mixed_handle_chain_candidates() -> usize {
    MIXED_HANDLE_CHAIN_CANDIDATES.get()
}

#[cfg(test)]
fn record_mixed_handle_chain_candidate() {
    MIXED_HANDLE_CHAIN_CANDIDATES.set(MIXED_HANDLE_CHAIN_CANDIDATES.get().saturating_add(1));
}

#[cfg(test)]
pub(crate) fn reset_before_comment_queries() {
    BEFORE_COMMENT_QUERIES.set(0);
    BEFORE_COMMENT_KEYS_INSPECTED.set(0);
}

#[cfg(test)]
pub(crate) fn before_comment_queries() -> (usize, usize) {
    (
        BEFORE_COMMENT_QUERIES.get(),
        BEFORE_COMMENT_KEYS_INSPECTED.get(),
    )
}

#[cfg(test)]
fn record_before_comment_query() {
    BEFORE_COMMENT_QUERIES.set(BEFORE_COMMENT_QUERIES.get().saturating_add(1));
}

#[cfg(test)]
fn record_before_comment_key_inspected() {
    BEFORE_COMMENT_KEYS_INSPECTED.set(BEFORE_COMMENT_KEYS_INSPECTED.get().saturating_add(1));
}

#[cfg(test)]
pub(crate) fn reset_commented_block_validation() {
    COMMENTED_BLOCK_VALIDATION.set((0, 0));
}

#[cfg(test)]
pub(crate) fn commented_block_validation() -> (usize, usize) {
    COMMENTED_BLOCK_VALIDATION.get()
}

#[cfg(test)]
fn record_commented_block_validation(bytes: usize) {
    let (count, total_bytes) = COMMENTED_BLOCK_VALIDATION.get();
    COMMENTED_BLOCK_VALIDATION.set((count + 1, total_bytes + bytes));
}
