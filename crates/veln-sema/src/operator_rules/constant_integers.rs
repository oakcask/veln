use std::collections::HashMap;
use veln_ast::{BinaryOp, Expr, ExprKind, NodeId, PrefixOp};
use veln_core::integer::evaluate_binary;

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
                evaluate_binary(*op, left, right)
            }
            _ => unreachable!("only operator expressions are cached"),
        }
    }
}
