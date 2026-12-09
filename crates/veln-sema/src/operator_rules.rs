// Static literal checks shared by body diagnostics and non-diagnostic queries.
use veln_ast::{BinaryOp, Expr, ExprKind};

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

pub(crate) fn is_literal_zero(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::IntLiteral(value) => {
            veln_literals::parse_integer_literal(value).is_ok_and(|literal| literal.value == 0)
        }
        ExprKind::Prefix {
            op: veln_ast::PrefixOp::Negate,
            expr,
        } => is_literal_zero(expr),
        _ => false,
    }
}
