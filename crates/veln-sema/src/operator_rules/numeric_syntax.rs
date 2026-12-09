use super::*;
use crate::semantic_model::Type;
use std::collections::HashMap;
use std::sync::Mutex;

// Only literal arithmetic has a context-independent numeric shape. All calls,
// places and lexical regions still need the ordinary scoped query. These facts
// select operator mode; they never certify admission or replace operand checks.
#[derive(Default)]
pub(crate) struct NumericSyntaxShapes {
    shapes: Mutex<HashMap<veln_ast::NodeId, Option<NumericKind>>>,
}

#[derive(Clone, Copy)]
enum NumericKind {
    Int,
    Float,
}

impl NumericSyntaxShapes {
    pub(crate) fn shape(&self, expr: &Expr) -> Option<Type> {
        self.kind(expr).map(|kind| match kind {
            NumericKind::Int => Type::int(),
            NumericKind::Float => Type::float(),
        })
    }

    fn kind(&self, expr: &Expr) -> Option<NumericKind> {
        #[cfg(test)]
        record_work();
        if let Some(kind) = self.shapes.lock().unwrap().get(&expr.node_id) {
            return *kind;
        }
        let kind = match &expr.kind {
            ExprKind::IntLiteral(_) => Some(NumericKind::Int),
            ExprKind::FloatLiteral { .. } => Some(NumericKind::Float),
            ExprKind::Prefix {
                op: veln_ast::PrefixOp::Negate,
                expr,
            } => self.kind(expr),
            ExprKind::Binary {
                op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
                left,
                right,
            } => match (self.kind(left), self.kind(right)) {
                (Some(NumericKind::Float), Some(_)) | (Some(_), Some(NumericKind::Float)) => {
                    Some(NumericKind::Float)
                }
                (Some(NumericKind::Int), Some(NumericKind::Int)) => Some(NumericKind::Int),
                _ => None,
            },
            _ => None,
        };
        self.shapes.lock().unwrap().insert(expr.node_id, kind);
        kind
    }
}

#[cfg(test)]
thread_local! {
    static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn record_work() {
    WORK.update(|work| work + 1);
}

#[cfg(test)]
pub(crate) fn take_work() -> usize {
    WORK.replace(0)
}
