use std::collections::HashMap;
use veln_ast::{BinaryOp, Expr, ExprKind, NodeId, PrefixOp};

/// Source-only evaluation, independent of the optimizer and lexical bindings.
/// Cache compound values and failures so nested divisors share subtree work.
#[derive(Default)]
pub(crate) struct ConstantIntegers(HashMap<NodeId, Option<i64>>);

impl ConstantIntegers {
    pub(crate) fn is_zero_divisor(&mut self, op: BinaryOp, divisor: &Expr) -> bool {
        super::divisor_operator_text(op).is_some() && self.evaluate(divisor) == Some(0)
    }

    fn evaluate(&mut self, expr: &Expr) -> Option<i64> {
        match &expr.kind {
            ExprKind::IntLiteral(text) => {
                Some(veln_literals::parse_integer_literal(text).ok()?.value)
            }
            ExprKind::Prefix { .. } | ExprKind::Binary { .. } => {
                if let Some(value) = self.0.get(&expr.node_id) {
                    return *value;
                }
                let value = self.evaluate_operator(expr);
                self.0.insert(expr.node_id, value);
                value
            }
            _ => None,
        }
    }

    fn evaluate_operator(&mut self, expr: &Expr) -> Option<i64> {
        match &expr.kind {
            ExprKind::Prefix { op, expr } => match op {
                PrefixOp::Negate => Some(self.evaluate(expr)?.wrapping_neg()),
                PrefixOp::BitwiseNot => Some(!self.evaluate(expr)?),
                PrefixOp::Not => None,
            },
            ExprKind::Binary { op, left, right } => {
                let left = self.evaluate(left)?;
                let right = self.evaluate(right)?;
                match op {
                    BinaryOp::Add => Some(left.wrapping_add(right)),
                    BinaryOp::Subtract => Some(left.wrapping_sub(right)),
                    BinaryOp::Multiply => Some(left.wrapping_mul(right)),
                    BinaryOp::Divide if right != 0 => Some(left.wrapping_div(right)),
                    BinaryOp::Remainder if right != 0 => Some(left.wrapping_rem(right)),
                    BinaryOp::BitwiseAnd => Some(left & right),
                    BinaryOp::BitwiseOr => Some(left | right),
                    BinaryOp::BitwiseXor => Some(left ^ right),
                    BinaryOp::ShiftLeft if (0..64).contains(&right) => Some(left << right),
                    BinaryOp::ShiftRight if (0..64).contains(&right) => Some(left >> right),
                    BinaryOp::ShiftRightLogical if (0..64).contains(&right) => {
                        Some(((left as u64) >> right) as i64)
                    }
                    _ => None,
                }
            }
            _ => unreachable!("only operator expressions are cached"),
        }
    }
}
