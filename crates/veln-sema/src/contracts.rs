use veln_ast::{ContractKind, PredicateRemainder};
use veln_literals::parse_integer_literal;
use veln_source::SourceFile;
use veln_syntax::{TokenKind, lex};

use std::{collections::HashMap, ops::Range};

use crate::semantic_model::{Binding, Type};

pub(crate) enum ContractValidation {
    Valid,
    InvalidRemainderOperands,
    NonBoolean { actual_type: String },
    UnsupportedConstruct { reason: &'static str },
    UnresolvedName { name: String },
    MissingField { base_type: String, field: String },
}

pub(crate) struct ContractCall {
    pub(crate) callee: String,
    pub(crate) args: Vec<String>,
    pub(crate) arg_ranges: Vec<Range<usize>>,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

pub(crate) fn contract_kind_text(kind: ContractKind) -> &'static str {
    match kind {
        ContractKind::Require => "require",
        ContractKind::Ensure => "ensure",
        ContractKind::Invariant => "invariant",
    }
}

pub(crate) fn predicate_is_statically_true(predicate: &str) -> bool {
    !predicate_has_float_literal(predicate)
        && !predicate_has_nonfoldable_remainder(predicate)
        && static_boolean_value(predicate) == StaticBooleanValue::True
}

pub(crate) fn predicate_is_statically_true_with_literal_bounds(predicate: &str) -> bool {
    !predicate_has_nonfoldable_remainder(predicate)
        && static_boolean_value_with_literal_bounds(predicate) == StaticBooleanValue::True
}

pub(crate) fn contract_predicate_is_statically_true(predicate: &str) -> bool {
    !predicate_has_float_literal(predicate)
        && !predicate_has_nonfoldable_remainder(predicate)
        && static_boolean_value_for_contract(predicate) == StaticBooleanValue::True
}

fn predicate_has_float_literal(predicate: &str) -> bool {
    lex(&SourceFile::new("<contract-predicate>", predicate))
        .tokens
        .iter()
        .any(|token| token.kind == TokenKind::Float)
}

pub(crate) fn contract_predicate_is_statically_true_with_remainders(
    predicate: &str,
    remainders: &[PredicateRemainder],
) -> bool {
    if remainders.is_empty() {
        return contract_predicate_is_statically_true(predicate);
    }
    let Some(folded) = predicate_with_folded_literal_remainders(predicate, remainders) else {
        return false;
    };
    static_boolean_value_for_remainder_contract(&folded) == StaticBooleanValue::True
}

pub(crate) fn contract_predicate_is_statically_true_with_float_literals(
    predicate: &str,
    remainders: &[PredicateRemainder],
    float_literals: &HashMap<String, u64>,
    bindings: &[Binding],
    call_type: &impl Fn(&str) -> Option<Type>,
) -> bool {
    let is_statically_true = if float_literals.is_empty() {
        contract_predicate_is_statically_true_with_remainders(predicate, remainders)
    } else {
        remainders.is_empty()
            && static_boolean_value_with_float_literals(predicate, float_literals)
                == StaticBooleanValue::True
    };
    is_statically_true
        && !predicate_has_symbol_dependent_float_comparison(
            predicate,
            float_literals,
            bindings,
            call_type,
        )
}

fn predicate_has_symbol_dependent_float_comparison(
    predicate: &str,
    float_literals: &HashMap<String, u64>,
    bindings: &[Binding],
    call_type: &impl Fn(&str) -> Option<Type>,
) -> bool {
    let has_float_binding = bindings
        .iter()
        .any(|binding| type_contains_float(&binding.ty));
    let has_float_call = contract_calls(predicate).iter().any(|call| {
        call_type(&call.callee)
            .as_ref()
            .is_some_and(type_contains_float)
    });
    if !has_float_binding && !has_float_call {
        return false;
    }
    let predicate = strip_balanced_outer_parens(predicate.trim());
    for keyword in ["or", "and"] {
        let clauses = split_top_level_keyword(predicate, keyword);
        if clauses.len() > 1 {
            return clauses.into_iter().any(|clause| {
                predicate_has_symbol_dependent_float_comparison(
                    clause,
                    float_literals,
                    bindings,
                    call_type,
                )
            });
        }
    }
    if let Some(inner) = whole_negated_predicate_inner(predicate) {
        return predicate_has_symbol_dependent_float_comparison(
            inner,
            float_literals,
            bindings,
            call_type,
        );
    }
    for operators in [&["==", "!="][..], &["<=", ">=", "<", ">"][..]] {
        let Some((left, operator, right)) = split_top_level_operator_group(predicate, operators)
        else {
            continue;
        };
        if float_comparison_requires_runtime(
            left,
            operator,
            right,
            float_literals,
            bindings,
            call_type,
        ) {
            return true;
        }
        return predicate_has_symbol_dependent_float_comparison(
            left,
            float_literals,
            bindings,
            call_type,
        ) || predicate_has_symbol_dependent_float_comparison(
            right,
            float_literals,
            bindings,
            call_type,
        );
    }
    false
}

fn float_comparison_requires_runtime(
    left: &str,
    operator: &str,
    right: &str,
    float_literals: &HashMap<String, u64>,
    bindings: &[Binding],
    call_type: &impl Fn(&str) -> Option<Type>,
) -> bool {
    let has_float_operand = [left, right].into_iter().any(|operand| {
        predicate_type_with_calls(operand, bindings, call_type) == Some(Type::float())
    });
    if !has_float_operand {
        return false;
    }
    if indexed_float_literal_bits(left, float_literals).is_some()
        && indexed_float_literal_bits(right, float_literals).is_some()
    {
        return false;
    }
    !(matches!(operator, "<" | ">")
        && compact_predicate_text(left) == compact_predicate_text(right))
}

fn type_contains_float(ty: &Type) -> bool {
    match ty {
        Type::InferenceSlot(_) | Type::RecoverySlot(_) => false,
        Type::Unknown => false,
        Type::Named { name, args, .. } | Type::VariantRefinement { name, args, .. } => {
            (name == "Float" && args.is_empty()) || args.iter().any(type_contains_float)
        }
        Type::Record(fields) => fields
            .iter()
            .any(|(_, field_type)| type_contains_float(field_type)),
        Type::Function {
            params,
            variadic,
            return_type,
            ..
        } => {
            params.iter().any(type_contains_float)
                || variadic.as_deref().is_some_and(type_contains_float)
                || type_contains_float(return_type)
        }
    }
}

fn static_boolean_value_with_float_literals(
    predicate: &str,
    float_literals: &HashMap<String, u64>,
) -> StaticBooleanValue {
    let predicate = strip_balanced_outer_parens(predicate.trim());
    let clauses = split_top_level_keyword(predicate, "or");
    if clauses.len() > 1 {
        return if clauses.into_iter().any(|clause| {
            static_boolean_value_with_float_literals(clause, float_literals)
                == StaticBooleanValue::True
        }) {
            StaticBooleanValue::True
        } else {
            StaticBooleanValue::Unknown
        };
    }
    let clauses = split_top_level_keyword(predicate, "and");
    if clauses.len() > 1 {
        return if clauses.into_iter().all(|clause| {
            static_boolean_value_with_float_literals(clause, float_literals)
                == StaticBooleanValue::True
        }) {
            StaticBooleanValue::True
        } else {
            StaticBooleanValue::Unknown
        };
    }
    for operators in [&["==", "!="][..], &["<=", ">=", "<", ">"][..]] {
        let Some((left, operator, right)) = split_top_level_operator_group(predicate, operators)
        else {
            continue;
        };
        let (Some(left_bits), Some(right_bits)) = (
            indexed_float_literal_bits(left, float_literals),
            indexed_float_literal_bits(right, float_literals),
        ) else {
            return static_non_float_boolean_value(predicate);
        };
        let left = f64::from_bits(left_bits);
        let right = f64::from_bits(right_bits);
        let value = match operator {
            "==" => left == right,
            "!=" => left != right,
            "<" => left < right,
            "<=" => left <= right,
            ">" => left > right,
            ">=" => left >= right,
            _ => return StaticBooleanValue::Unknown,
        };
        return if value {
            StaticBooleanValue::True
        } else {
            StaticBooleanValue::False
        };
    }
    static_non_float_boolean_value(predicate)
}

fn static_non_float_boolean_value(predicate: &str) -> StaticBooleanValue {
    if predicate_has_float_literal(predicate) {
        StaticBooleanValue::Unknown
    } else {
        static_boolean_value_for_contract(predicate)
    }
}

fn indexed_float_literal_bits(text: &str, float_literals: &HashMap<String, u64>) -> Option<u64> {
    let text = strip_balanced_outer_parens(text.trim());
    if let Some(magnitude) = text.strip_prefix('-') {
        return indexed_float_literal_bits(magnitude, float_literals)
            .map(|bits| bits ^ (1_u64 << 63));
    }
    float_literals.get(text).copied()
}

pub(crate) fn predicate_with_folded_literal_remainders(
    predicate: &str,
    remainders: &[PredicateRemainder],
) -> Option<String> {
    if remainders.is_empty() {
        return Some(predicate.to_string());
    }
    let flow_shape = predicate_with_remainder_markers(predicate, remainders)?;
    let folded = predicate_with_folded_remainder_chains(predicate, remainders)?;
    predicate_with_runtime_integer_remainder_arithmetic(&flow_shape, &folded)
}

fn predicate_with_remainder_markers(
    predicate: &str,
    remainders: &[PredicateRemainder],
) -> Option<String> {
    let chains = veln_ast::index_predicate_remainder_chains(predicate, remainders)?;
    let mut marked = String::with_capacity(predicate.len());
    let mut cursor = 0;
    for chain in chains {
        if chain.predicate_range.start < cursor {
            continue;
        }
        marked.push_str(&predicate[cursor..chain.predicate_range.start]);
        marked.push_str("0%1");
        cursor = chain.predicate_range.end;
    }
    marked.push_str(&predicate[cursor..]);
    Some(marked)
}

fn predicate_with_runtime_integer_remainder_arithmetic(
    marked: &str,
    folded: &str,
) -> Option<String> {
    // Preserve each source arithmetic node's type after its literal remainder
    // children have been folded. Int-only ancestors use runtime fixed-width
    // behavior, while a Float ancestor remains visible to exact-number
    // reasoning instead of inheriting the remainder node's Int type.
    let marked = strip_balanced_outer_parens(marked.trim());
    let folded = strip_balanced_outer_parens(folded.trim());
    if !marked.contains('%') {
        return Some(folded.to_string());
    }

    if let Some(transformed) = folded_remainder_boolean_expression(marked, folded)? {
        return Some(transformed);
    }
    if let Some(transformed) = folded_remainder_comparison_expression(marked, folded)? {
        return Some(transformed);
    }

    if let (Some(marked_inner), Some(folded_inner)) =
        (marked.strip_prefix("not "), folded.strip_prefix("not "))
    {
        return Some(format!(
            "not ({})",
            predicate_with_runtime_integer_remainder_arithmetic(marked_inner, folded_inner)?,
        ));
    }

    folded_remainder_numeric_expression(marked, folded).map(|expression| expression.text)
}

fn folded_remainder_boolean_expression(marked: &str, folded: &str) -> Option<Option<String>> {
    for keyword in ["or", "and"] {
        let marked_clauses = split_top_level_keyword(marked, keyword);
        if marked_clauses.len() < 2 {
            continue;
        }
        let folded_clauses = split_top_level_keyword(folded, keyword);
        if marked_clauses.len() != folded_clauses.len() {
            return None;
        }
        let mut transformed = String::with_capacity(folded.len());
        for (index, (marked_clause, folded_clause)) in
            marked_clauses.into_iter().zip(folded_clauses).enumerate()
        {
            if index > 0 {
                transformed.push(' ');
                transformed.push_str(keyword);
                transformed.push(' ');
            }
            transformed.push('(');
            transformed.push_str(&predicate_with_runtime_integer_remainder_arithmetic(
                marked_clause,
                folded_clause,
            )?);
            transformed.push(')');
        }
        return Some(Some(transformed));
    }
    Some(None)
}

fn folded_remainder_comparison_expression(marked: &str, folded: &str) -> Option<Option<String>> {
    for operators in [&["==", "!="][..], &["<=", ">=", "<", ">"][..]] {
        let Some((marked_left, operator, marked_right)) =
            split_top_level_operator_group(marked, operators)
        else {
            continue;
        };
        let (folded_left, folded_operator, folded_right) =
            split_top_level_operator_group(folded, operators)?;
        if operator != folded_operator {
            return None;
        }
        return Some(Some(format!(
            "({}) {operator} ({})",
            predicate_with_runtime_integer_remainder_arithmetic(marked_left, folded_left)?,
            predicate_with_runtime_integer_remainder_arithmetic(marked_right, folded_right)?,
        )));
    }
    Some(None)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FoldedNumericType {
    Int,
    Float,
}

struct FoldedNumericExpression {
    text: String,
    ty: FoldedNumericType,
    contains_remainder: bool,
}

fn folded_remainder_numeric_expression(
    marked: &str,
    folded: &str,
) -> Option<FoldedNumericExpression> {
    let marked = strip_balanced_outer_parens(marked.trim());
    let folded = strip_balanced_outer_parens(folded.trim());

    if let Some(expression) = folded_remainder_binary_expression(marked, folded)? {
        return Some(expression);
    }
    if let Some(expression) = folded_remainder_prefix_expression(marked, folded)? {
        return Some(expression);
    }
    folded_remainder_numeric_leaf(marked, folded)
}

fn folded_remainder_binary_expression(
    marked: &str,
    folded: &str,
) -> Option<Option<FoldedNumericExpression>> {
    for operators in [
        &["|"][..],
        &["^"][..],
        &["&"][..],
        &[">>>", ">>", "<<"][..],
        &["+", "-"][..],
        &["*", "/", "%"][..],
    ] {
        let Some((marked_left, operator, marked_right)) =
            split_top_level_operator_group(marked, operators)
        else {
            continue;
        };
        let Some((folded_left, folded_operator, folded_right)) =
            split_top_level_operator_group(folded, operators)
        else {
            break;
        };
        if operator != folded_operator {
            return None;
        }
        let left = folded_remainder_numeric_expression(marked_left, folded_left)?;
        let right = folded_remainder_numeric_expression(marked_right, folded_right)?;
        return combine_folded_remainder_binary(operator, left, right).map(Some);
    }
    Some(None)
}

fn combine_folded_remainder_binary(
    operator: &str,
    left: FoldedNumericExpression,
    right: FoldedNumericExpression,
) -> Option<FoldedNumericExpression> {
    let contains_remainder = left.contains_remainder || right.contains_remainder;
    let ty = if matches!(operator, "|" | "^" | "&" | ">>>" | ">>" | "<<" | "%") {
        FoldedNumericType::Int
    } else if left.ty == FoldedNumericType::Float || right.ty == FoldedNumericType::Float {
        FoldedNumericType::Float
    } else {
        FoldedNumericType::Int
    };
    let text = format!("({} {operator} {})", left.text, right.text);
    let text = fold_runtime_integer_expression(text, ty, contains_remainder)?;
    Some(FoldedNumericExpression {
        text,
        ty,
        contains_remainder,
    })
}

fn folded_remainder_prefix_expression(
    marked: &str,
    folded: &str,
) -> Option<Option<FoldedNumericExpression>> {
    for prefix in ["-", "~"] {
        let (Some(marked_inner), Some(folded_inner)) =
            (marked.strip_prefix(prefix), folded.strip_prefix(prefix))
        else {
            continue;
        };
        let inner = folded_remainder_numeric_expression(marked_inner, folded_inner)?;
        let ty = if prefix == "~" {
            FoldedNumericType::Int
        } else {
            inner.ty
        };
        let text = format!("{prefix}({})", inner.text);
        let text = fold_runtime_integer_expression(text, ty, inner.contains_remainder)?;
        return Some(Some(FoldedNumericExpression {
            text,
            ty,
            contains_remainder: inner.contains_remainder,
        }));
    }
    Some(None)
}

fn fold_runtime_integer_expression(
    text: String,
    ty: FoldedNumericType,
    contains_remainder: bool,
) -> Option<String> {
    if ty == FoldedNumericType::Int && contains_remainder {
        static_integer_expression(&text).map(|value| value.to_string())
    } else {
        Some(text)
    }
}

fn folded_remainder_numeric_leaf(marked: &str, folded: &str) -> Option<FoldedNumericExpression> {
    if marked.contains('%') {
        return Some(FoldedNumericExpression {
            text: static_integer_expression(folded)?.to_string(),
            ty: FoldedNumericType::Int,
            contains_remainder: true,
        });
    }

    let ty = if is_float_literal(marked) {
        FoldedNumericType::Float
    } else {
        static_integer_expression(marked)?;
        FoldedNumericType::Int
    };
    Some(FoldedNumericExpression {
        text: folded.to_string(),
        ty,
        contains_remainder: false,
    })
}

fn predicate_with_folded_remainder_chains(
    predicate: &str,
    remainders: &[PredicateRemainder],
) -> Option<String> {
    let chains = veln_ast::index_predicate_remainder_chains(predicate, remainders)?;
    let mut folded = String::with_capacity(predicate.len());
    let mut cursor = 0;
    for chain in chains {
        if chain.predicate_range.start < cursor {
            continue;
        }
        let chain_remainders = &remainders[chain.remainder_range];
        folded.push_str(&predicate[cursor..chain.predicate_range.start]);
        folded.push_str(
            &flat_remainder_chain_value(predicate, chain_remainders)?
                .as_i64()?
                .to_string(),
        );
        cursor = chain.predicate_range.end;
    }
    folded.push_str(&predicate[cursor..]);
    Some(folded)
}

fn flat_remainder_chain_value(
    predicate: &str,
    remainders: &[PredicateRemainder],
) -> Option<StaticNumber> {
    let first = remainders.first()?;
    let mut value = StaticNumber::integer(static_integer_expression(first.left_text(predicate))?);
    for remainder in remainders {
        let right =
            StaticNumber::integer(static_integer_expression(remainder.right_text(predicate))?);
        value = static_multiplicative_operation(value, "%", right)?;
    }
    Some(value)
}

pub(crate) fn predicate_is_statically_false(predicate: &str) -> bool {
    static_boolean_value(predicate) == StaticBooleanValue::False
}

pub(crate) fn predicate_has_nonfoldable_remainder_with_remainders(
    predicate: &str,
    remainders: &[PredicateRemainder],
) -> bool {
    if remainders.is_empty() {
        return predicate_has_nonfoldable_remainder(predicate);
    }
    veln_ast::predicate_remainder_chain_ranges(remainders)
        .into_iter()
        .any(|range| flat_remainder_chain_value(predicate, &remainders[range]).is_none())
}

mod boolean_cases;
mod boolean_core;
mod case_and_order;
mod contract_calls;
mod exact_numbers;
mod field_access;
mod literal_order;
mod predicate_remainder_typing;
mod predicate_shapes;
mod predicate_typing;
mod static_literals;

use boolean_cases::*;
use boolean_core::*;
use case_and_order::*;
pub(crate) use exact_numbers::{ExactNumber, ExactRational, parse_quoted_string_literal};
use field_access::*;
use literal_order::*;
use predicate_remainder_typing::*;
use predicate_shapes::*;
use predicate_typing::*;
use static_literals::*;

#[cfg(test)]
pub(crate) use boolean_core::{
    reset_static_boolean_work, take_static_boolean_work,
    take_wide_boolean_full_width_fallback_bytes,
};
pub(crate) use contract_calls::{
    contract_calls, is_contract_keyword, referenced_name_paths, referenced_names,
};
pub(crate) use predicate_remainder_typing::{
    PredicateRemainderTypingContext, missing_contract_field, predicate_is_boolean_with_calls,
    predicate_type_with_remainder_context,
};
#[cfg(test)]
pub(crate) use predicate_remainder_typing::{
    RemainderTypingIndexWork, reset_predicate_typing_work, reset_remainder_typing_index_work,
    take_predicate_typing_work, take_remainder_typing_index_work,
};
pub(crate) use predicate_typing::{
    predicate_has_invalid_remainder_operands, predicate_literal_is_zero,
    predicate_remainder_operand_mismatch, predicate_rendered_type_with_calls,
};
pub(crate) use static_literals::predicate_has_nonfoldable_remainder;

#[cfg(test)]
mod static_reasoning_tests;
