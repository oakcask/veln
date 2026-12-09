use super::*;
use crate::semantic_model::Type;
use std::collections::HashMap;

// A recursive arithmetic check owns this table. Do not carry it across a call,
// lexical region or retry: those can complete or replace a referenced binding.
// Only closed primitive leaves contribute shapes; ordinary checking still visits
// every operand, including its admission and defer capture writes.
#[derive(Default)]
pub(crate) struct LexicalNumericShapes {
    shapes: HashMap<veln_ast::NodeId, Option<Type>>,
}

impl LexicalNumericShapes {
    pub(crate) fn enter(
        &mut self,
        expr: &Expr,
        mut local: impl FnMut(&str) -> Option<Type>,
    ) -> Option<Box<Self>> {
        if self.shapes.contains_key(&expr.node_id) || !is_arithmetic(expr) {
            return None;
        }
        // Only a saved region needs indirection: recursive checker frames must
        // retain a small rollback handle rather than a complete table header.
        let previous = Box::new(std::mem::take(self));
        self.collect(expr, &mut local);
        Some(previous)
    }

    pub(crate) fn shape(&self, expr: &Expr) -> Option<Type> {
        self.shapes.get(&expr.node_id).and_then(Clone::clone)
    }

    fn collect(
        &mut self,
        expr: &Expr,
        local: &mut impl FnMut(&str) -> Option<Type>,
    ) -> Option<Type> {
        #[cfg(test)]
        record_numeric_shape_work();
        let ty = match &expr.kind {
            ExprKind::IntLiteral(_) => Some(Type::int()),
            ExprKind::FloatLiteral { .. } => Some(Type::float()),
            ExprKind::NamePath { segments, .. } => match segments.as_slice() {
                [name] => local(name).filter(|ty| *ty == Type::int() || *ty == Type::float()),
                _ => None,
            },
            ExprKind::Prefix {
                op: veln_ast::PrefixOp::Negate,
                expr,
            } => self.collect(expr, local),
            ExprKind::Binary {
                op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
                left,
                right,
            } => match (self.collect(left, local), self.collect(right, local)) {
                (Some(left), Some(right)) => {
                    Some(if left == Type::float() || right == Type::float() {
                        Type::float()
                    } else {
                        Type::int()
                    })
                }
                _ => None,
            },
            // No descent through boundaries with binding, completion or call
            // effects. A nested arithmetic check opens a fresh region there.
            _ => None,
        };
        self.shapes.insert(expr.node_id, ty.clone());
        ty
    }
}

fn is_arithmetic(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Prefix {
            op: veln_ast::PrefixOp::Negate,
            ..
        } | ExprKind::Binary {
            op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
            ..
        }
    )
}
