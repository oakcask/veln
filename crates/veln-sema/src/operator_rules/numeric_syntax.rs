use super::*;
use crate::semantic_model::Type;
use std::collections::HashMap;
use std::sync::Mutex;
use veln_source::SourcePath;

// Only literal arithmetic has a context-independent numeric shape. All calls,
// places and lexical regions still need the ordinary scoped query. These facts
// select operator mode; they never certify admission or replace operand checks.
#[derive(Default)]
pub(crate) struct NumericSyntaxShapes {
    shapes: Mutex<HashMap<SourceOwner, HashMap<veln_ast::NodeId, Option<NumericKind>>>>,
}

// NodeIds restart in every lowered source. Package-relative paths may also be
// identical across dependencies, so a path alone is not a source identity.
// These caches belong to one immutable analysis environment (or one scoped
// inference query); the owner and path select the source within that lifetime.
#[derive(PartialEq, Eq, Hash)]
struct SourceOwner {
    package: Option<String>,
    module: Option<String>,
    path: SourcePath,
}

#[derive(Clone, Copy)]
enum NumericKind {
    Int,
    Float,
}

impl NumericSyntaxShapes {
    pub(crate) fn shape(
        &self,
        expr: &Expr,
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> Option<Type> {
        let owner = SourceOwner {
            package: current_package.map(str::to_owned),
            module: current_module.map(str::to_owned),
            path: expr.span.file.clone(),
        };
        let mut sources = self.shapes.lock().unwrap();
        let shapes = sources.entry(owner).or_default();
        Self::kind(expr, shapes).map(|kind| match kind {
            NumericKind::Int => Type::int(),
            NumericKind::Float => Type::float(),
        })
    }

    fn kind(
        expr: &Expr,
        shapes: &mut HashMap<veln_ast::NodeId, Option<NumericKind>>,
    ) -> Option<NumericKind> {
        #[cfg(test)]
        record_work();
        if let Some(kind) = shapes.get(&expr.node_id) {
            return *kind;
        }
        let kind = match &expr.kind {
            ExprKind::IntLiteral(_) => Some(NumericKind::Int),
            ExprKind::FloatLiteral { .. } => Some(NumericKind::Float),
            ExprKind::Prefix {
                op: veln_ast::PrefixOp::Negate,
                expr,
            } => Self::kind(expr, shapes),
            ExprKind::Binary {
                op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
                left,
                right,
            } => match (Self::kind(left, shapes), Self::kind(right, shapes)) {
                (Some(NumericKind::Float), Some(_)) | (Some(_), Some(NumericKind::Float)) => {
                    Some(NumericKind::Float)
                }
                (Some(NumericKind::Int), Some(NumericKind::Int)) => Some(NumericKind::Int),
                _ => None,
            },
            _ => None,
        };
        shapes.insert(expr.node_id, kind);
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

// Categorize real work before cache lookup as well as work on a miss. Keep the
// original aggregate counter so existing workload caps cannot silently weaken.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NumericShapeWork {
    pub(crate) references: usize,
    pub(crate) captures: usize,
    pub(crate) facts: usize,
    pub(crate) private_visits: usize,
}

#[cfg(test)]
thread_local! {
    static DETAILS: std::cell::Cell<NumericShapeWork> = const {
        std::cell::Cell::new(NumericShapeWork {
            references: 0, captures: 0, facts: 0, private_visits: 0,
        })
    };
}

#[cfg(test)]
pub(crate) fn take_work_details() -> NumericShapeWork {
    DETAILS.replace(NumericShapeWork::default())
}

#[cfg(test)]
macro_rules! work_counter {
    ($name:ident, $field:ident) => {
        pub(crate) fn $name() {
            record_work();
            DETAILS.update(|mut work| {
                work.$field += 1;
                work
            });
        }
    };
}
#[cfg(test)]
work_counter!(record_reference_work, references);
#[cfg(test)]
work_counter!(record_capture_work, captures);
#[cfg(test)]
work_counter!(record_fact_work, facts);
#[cfg(test)]
work_counter!(record_private_work, private_visits);
