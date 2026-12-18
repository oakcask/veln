// Operator-specific rules shared by body diagnostics and non-diagnostic queries.
use veln_ast::{BinaryOp, Expr, ExprKind};
mod constant_integers;
mod lexical_numeric;
pub(crate) use constant_integers::ConstantIntegers;
mod numeric_syntax;
pub(crate) use lexical_numeric::{LexicalNumericShapes, capture_independent_numeric_leaf};
pub(crate) use numeric_syntax::NumericSyntaxShapes;
#[cfg(test)]
pub(crate) use numeric_syntax::{
    record_capture_work as record_numeric_capture_work,
    record_fact_work as record_numeric_fact_work,
    record_private_work as record_numeric_private_work,
    record_reference_work as record_numeric_reference_work,
    record_work as record_numeric_shape_work, take_work as take_numeric_shape_work,
    take_work_details as take_numeric_shape_work_details,
};

pub(crate) fn shift_operator_text(op: BinaryOp) -> Option<&'static str> {
    match op {
        BinaryOp::ShiftLeft => Some("<<"),
        BinaryOp::ShiftRight => Some(">>"),
        BinaryOp::ShiftRightLogical => Some(">>>"),
        _ => None,
    }
}

pub(crate) fn invalid_literal_shift_count(op: BinaryOp, expr: &Expr) -> Option<i64> {
    shift_operator_text(op)?;
    let value = match &expr.kind {
        ExprKind::IntLiteral(text) => veln_literals::parse_integer_literal(text).ok()?.value,
        ExprKind::Prefix {
            op: veln_ast::PrefixOp::Negate,
            expr,
        } => match &expr.kind {
            ExprKind::IntLiteral(text) => -veln_literals::parse_integer_literal(text).ok()?.value,
            _ => return None,
        },
        _ => return None,
    };
    (!(0..=63).contains(&value)).then_some(value)
}

pub(crate) fn divisor_operator_text(op: BinaryOp) -> Option<&'static str> {
    match op {
        BinaryOp::Divide => Some("/"),
        BinaryOp::Remainder => Some("%"),
        _ => None,
    }
}

// The initializer type check retains the pre-existing syntax-only remainder
// check, including negated integer literals, without evaluating arithmetic.
pub(crate) fn is_literal_zero_remainder(op: BinaryOp, mut divisor: &Expr) -> bool {
    if op != BinaryOp::Remainder {
        return false;
    }
    while let ExprKind::Prefix {
        op: veln_ast::PrefixOp::Negate,
        expr,
    } = &divisor.kind
    {
        divisor = expr;
    }
    matches!(&divisor.kind, ExprKind::IntLiteral(text)
        if veln_literals::parse_integer_literal(text).is_ok_and(|literal| literal.value == 0))
}

// Outside source-ordered regions, a conclusive small peer can avoid
// reopening a growing generic operand in every nested operator.
pub(crate) fn numeric_query_order<'a>(
    left: &'a Expr,
    right: &'a Expr,
    may_reorder: bool,
) -> [&'a Expr; 2] {
    let size = |expr: &Expr| expr.span.end.offset - expr.span.start.offset;
    if may_reorder && size(right) < size(left) {
        [right, left]
    } else {
        [left, right]
    }
}

// Closed branch tails can establish Float before an unresolved call peer is
// queried. Limit the preflight to this pair: normal caches handle growing
// arithmetic subtrees and source-ordered regions still inspect their captures.
pub(crate) fn structured_float_peer(
    operands: &[&Expr],
    mut syntax: impl FnMut(&Expr) -> Option<crate::semantic_model::Type>,
) -> Option<crate::semantic_model::Type> {
    use crate::semantic_model::Type;
    let [left, right] = operands else {
        return None;
    };
    for (block, peer) in [(left, right), (right, left)] {
        if matches!(block.kind, ExprKind::Begin { .. } | ExprKind::If { .. })
            && matches!(peer.kind, ExprKind::Call { .. })
            && syntax(block) == Some(Type::float())
        {
            return Some(Type::float());
        }
    }
    None
}

// Choose context from independent shapes, not from accepted invocations. An
// unanswered query must not fabricate an Int bound for an omitted generic call.
pub(crate) fn numeric_operand_type(
    expected: Option<&crate::semantic_model::Type>,
    operands: &[&Expr],
    mut shape: impl FnMut(&Expr) -> Option<crate::semantic_model::Type>,
) -> Option<crate::semantic_model::Type> {
    use crate::semantic_model::Type;
    if operands
        .iter()
        .any(|expr| matches!(expr.kind, ExprKind::FloatLiteral { .. }))
    {
        return Some(Type::float());
    }
    let mut complete = true;
    let mut has_int = false;
    for expr in operands {
        match shape(expr) {
            Some(ty) if ty == Type::float() => return Some(ty),
            Some(ty) if ty == Type::int() => has_int = true,
            Some(ty) if !ty.contains_unknown() => {}
            _ => complete = false,
        }
    }
    if complete {
        Some(Type::int())
    } else if !has_int && expected == Some(&Type::float()) {
        // A result hint may complete an unresolved operand, but it cannot
        // replace an already determined integer type.
        Some(Type::float())
    } else {
        None
    }
}

pub(crate) fn operator_operand_type(
    expr: &Expr,
    expected: Option<&crate::semantic_model::Type>,
    may_reorder: bool,
    mut syntax: impl FnMut(&Expr) -> Option<crate::semantic_model::Type>,
    shape: impl FnMut(&Expr) -> Option<crate::semantic_model::Type>,
) -> Option<crate::semantic_model::Type> {
    use crate::semantic_model::Type;
    match &expr.kind {
        ExprKind::Prefix {
            op: veln_ast::PrefixOp::Negate,
            expr,
        } => numeric_operand_type(expected, &[expr], shape),
        ExprKind::Prefix {
            op: veln_ast::PrefixOp::Not,
            ..
        } => Some(Type::bool()),
        ExprKind::Prefix {
            op: veln_ast::PrefixOp::BitwiseNot,
            ..
        } => Some(Type::int()),
        ExprKind::Binary { op, left, right } => match op {
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual => {
                let hint = matches!(
                    op,
                    BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide
                )
                .then_some(expected)
                .flatten();
                if may_reorder && let Some(ty) = structured_float_peer(&[left, right], &mut syntax)
                {
                    return Some(ty);
                }
                numeric_operand_type(hint, &numeric_query_order(left, right, may_reorder), shape)
            }
            BinaryOp::Or | BinaryOp::And => Some(Type::bool()),
            BinaryOp::Remainder
            | BinaryOp::BitwiseOr
            | BinaryOp::BitwiseXor
            | BinaryOp::BitwiseAnd
            | BinaryOp::ShiftLeft
            | BinaryOp::ShiftRight
            | BinaryOp::ShiftRightLogical => Some(Type::int()),
            BinaryOp::Equal | BinaryOp::NotEqual | BinaryOp::PipeGreater => None,
        },
        _ => None,
    }
}

// A complete explicit instance is fixed independently of operand context. In contrast,
// an omitted ordinary call still receives the operator's expected result and
// must validate the arguments of that selected instance.
pub(crate) fn operand_expected_type<'a>(
    expr: &Expr,
    expected: Option<&'a crate::semantic_model::Type>,
) -> Option<&'a crate::semantic_model::Type> {
    expected.filter(|ty| **ty != crate::semantic_model::Type::float() || !has_explicit_result(expr))
}

fn has_explicit_result(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Call { callee, .. } => matches!(callee.kind, ExprKind::TypeApply { .. }),
        // A begin block forwards result context only to its tail. Earlier
        // statements retain their own annotations and argument constraints.
        ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => {
            matches!(body.last().map(|line| &line.kind),
                Some(veln_ast::BodyLineKind::Expr { expr }) if has_explicit_result(expr))
        }
        _ => false,
    }
}
