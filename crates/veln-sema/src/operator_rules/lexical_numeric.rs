use super::*;
use crate::semantic_model::Type;
use std::collections::HashMap;

// A recursive arithmetic check owns this table. Do not carry it across a call,
// lexical region or retry: those can complete or replace a referenced binding.
// Closed primitive leaves are cheap to index eagerly. Structured leaves are
// queried lazily and retained only with fixed lexical inputs. Real checking
// still visits every operand, including admission and defer capture writes.
#[derive(Default)]
pub(crate) struct LexicalNumericShapes {
    pub(crate) dependencies: std::cell::OnceCell<std::rc::Rc<crate::types::ReferenceDependencies>>,
    shapes: HashMap<veln_ast::NodeId, IndexedShape>,
    structured: std::cell::RefCell<HashMap<veln_ast::NodeId, Option<Type>>>,
    discovered: std::cell::RefCell<HashMap<veln_ast::NodeId, Option<Type>>>,
    ordered: std::cell::OnceCell<Box<OrderedNumericShapes>>,
    fallback: std::cell::RefCell<Option<Box<crate::types::NumericShapeCache>>>,
}

struct IndexedShape {
    ty: Option<Type>,
    entry_discovery: EntryDiscovery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryDiscovery {
    Independent,
    SourceOrdered,
    Ineligible,
}

impl EntryDiscovery {
    fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Self::Ineligible, _) | (_, Self::Ineligible) => Self::Ineligible,
            (Self::SourceOrdered, _) | (_, Self::SourceOrdered) => Self::SourceOrdered,
            (Self::Independent, Self::Independent) => Self::Independent,
        }
    }
}

// Keep the source-order session off recursive inference frames, and allocate it
// only when independent discovery cannot handle a fixed-input region.
#[derive(Default)]
struct OrderedNumericShapes {
    shapes: std::cell::RefCell<HashMap<veln_ast::NodeId, Type>>,
    captures: std::cell::RefCell<crate::types::NumericShapeCaptures>,
}

impl LexicalNumericShapes {
    pub(crate) fn dependencies(&self) -> &std::rc::Rc<crate::types::ReferenceDependencies> {
        self.dependencies.get_or_init(Default::default)
    }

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
        let dependencies = self.dependencies.clone();
        let previous = Box::new(std::mem::take(self));
        self.dependencies = dependencies;
        self.collect(expr, &mut local);
        Some(previous)
    }

    pub(crate) fn fallback_cache(
        &self,
    ) -> std::cell::RefMut<'_, Option<Box<crate::types::NumericShapeCache>>> {
        self.fallback.borrow_mut()
    }

    pub(crate) fn shape(&self, expr: &Expr) -> Option<Type> {
        self.shapes
            .get(&expr.node_id)
            .and_then(|shape| shape.ty.clone())
            .or_else(|| {
                self.discovered
                    .borrow()
                    .get(&expr.node_id)
                    .and_then(Clone::clone)
            })
    }

    // Only query structured leaves when operator mode actually needs them.
    // Eager discovery would re-enter generic subtrees even under a conclusive
    // Float context. Fixed lexical inputs let a result compose once across
    // overlapping arithmetic prefixes, without rebuilding prefix captures.
    pub(crate) fn shape_with_stable_leaves(
        &self,
        expr: &Expr,
        mut leaf: impl FnMut(&Expr) -> Option<Type>,
    ) -> Option<Type> {
        self.structured_shape(expr, &mut leaf)
    }

    fn structured_shape(
        &self,
        expr: &Expr,
        leaf: &mut impl FnMut(&Expr) -> Option<Type>,
    ) -> Option<Type> {
        #[cfg(test)]
        record_numeric_shape_work();
        if let Some(ty) = self.shape(expr) {
            return Some(ty);
        }
        if let Some(ty) = self.discovered.borrow().get(&expr.node_id) {
            return ty.clone();
        }
        // Nested lexical/call regions own fresh tables. Never retain entries
        // for their internal nodes under this region's binding snapshot.
        self.shapes.get(&expr.node_id)?;
        let ty = match &expr.kind {
            ExprKind::Prefix {
                op: veln_ast::PrefixOp::Negate,
                expr,
            } => self.structured_shape(expr, leaf),
            ExprKind::Binary {
                op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
                left,
                right,
            } => match (
                self.structured_shape(left, leaf),
                self.structured_shape(right, leaf),
            ) {
                (Some(left), Some(right)) => {
                    Some(if left == Type::float() || right == Type::float() {
                        Type::float()
                    } else {
                        Type::int()
                    })
                }
                _ => None,
            },
            _ if self.structured.borrow().contains_key(&expr.node_id) => {
                leaf(expr).filter(|ty| *ty == Type::int() || *ty == Type::float())
            }
            _ => None,
        };
        self.discovered
            .borrow_mut()
            .insert(expr.node_id, ty.clone());
        ty
    }

    pub(crate) fn ordered_captures(
        &self,
    ) -> std::cell::RefMut<'_, crate::types::NumericShapeCaptures> {
        self.ordered
            .get_or_init(Default::default)
            .captures
            .borrow_mut()
    }

    pub(crate) fn needs_ordered_discovery(&self, operands: &[&Expr]) -> bool {
        let mut discovery = EntryDiscovery::Independent;
        for expr in operands {
            discovery = discovery.combine(self.entry_discovery(expr));
            if discovery == EntryDiscovery::Ineligible {
                return false;
            }
        }
        discovery == EntryDiscovery::SourceOrdered
    }

    fn entry_discovery(&self, expr: &Expr) -> EntryDiscovery {
        self.shapes
            .get(&expr.node_id)
            .map_or(EntryDiscovery::Ineligible, |shape| shape.entry_discovery)
    }

    // Call this for *every* operand in source order, including known primitive
    // names and independent leaves: their references may authorize a later
    // replacement. The caller supplies scoped snapshots sharing capture cells,
    // never detached independent probes. Only result shapes survive, not
    // acceptance or tentative completion. Fixed inputs, owners and place facts
    // belong to this lexical arithmetic region; pending inputs are ineligible.
    pub(crate) fn shape_in_source_order(
        &self,
        expr: &Expr,
        mut leaf: impl FnMut(&Expr) -> Option<Type>,
    ) -> Option<Type> {
        self.ordered_shape(expr, &mut leaf)
    }

    fn ordered_shape(
        &self,
        expr: &Expr,
        leaf: &mut impl FnMut(&Expr) -> Option<Type>,
    ) -> Option<Type> {
        #[cfg(test)]
        record_numeric_shape_work();
        if self.entry_discovery(expr) == EntryDiscovery::Ineligible {
            return None;
        }
        let ordered = self.ordered.get_or_init(Default::default);
        if let Some(ty) = ordered.shapes.borrow().get(&expr.node_id) {
            return Some(ty.clone());
        }
        let ty = match &expr.kind {
            ExprKind::IntLiteral(_) => Some(Type::int()),
            ExprKind::FloatLiteral { .. } => Some(Type::float()),
            ExprKind::Prefix {
                op: veln_ast::PrefixOp::Negate,
                expr,
            } => self.ordered_shape(expr, leaf),
            ExprKind::Binary {
                op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
                left,
                right,
            } => {
                let left = self.ordered_shape(left, leaf);
                let right = self.ordered_shape(right, leaf);
                match (left, right) {
                    (Some(left), Some(right)) => {
                        Some(if left == Type::float() || right == Type::float() {
                            Type::float()
                        } else {
                            Type::int()
                        })
                    }
                    _ => None,
                }
            }
            _ => leaf(expr).filter(|ty| !ty.contains_unknown()),
        };
        if let Some(ty) = &ty {
            ordered.shapes.borrow_mut().insert(expr.node_id, ty.clone());
        }
        ty
    }

    fn collect(
        &mut self,
        expr: &Expr,
        local: &mut impl FnMut(&str) -> Option<Type>,
    ) -> Option<Type> {
        #[cfg(test)]
        record_numeric_shape_work();
        let mut leaf_discovery = EntryDiscovery::Ineligible;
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
            _ => {
                leaf_discovery = self.collect_structured_leaf(expr, local);
                None
            }
        };
        let entry_discovery = self.composed_entry_discovery(expr, &ty, leaf_discovery);
        self.shapes.insert(
            expr.node_id,
            IndexedShape {
                ty: ty.clone(),
                entry_discovery,
            },
        );
        ty
    }

    fn collect_structured_leaf(
        &mut self,
        expr: &Expr,
        local: &mut impl FnMut(&str) -> Option<Type>,
    ) -> EntryDiscovery {
        // Pending external inputs already rule out this fast path; avoid a
        // separate scope query until fixed inputs make the result reusable.
        if !self
            .dependencies()
            .capture_names(expr)
            .iter()
            .filter_map(|name| local(name))
            .all(|ty| !crate::types::monotype_needs_context(&ty))
        {
            return EntryDiscovery::Ineligible;
        }
        let scoped = self
            .dependencies()
            .requires_scoped_discovery(expr, &mut |name| local(name).is_some());
        if !scoped {
            self.structured.get_mut().insert(expr.node_id, None);
        }
        if scoped {
            EntryDiscovery::SourceOrdered
        } else {
            EntryDiscovery::Independent
        }
    }

    fn composed_entry_discovery(
        &self,
        expr: &Expr,
        ty: &Option<Type>,
        leaf_discovery: EntryDiscovery,
    ) -> EntryDiscovery {
        match &expr.kind {
            ExprKind::IntLiteral(_) | ExprKind::FloatLiteral { .. } | ExprKind::NamePath { .. }
                if ty.is_some() =>
            {
                EntryDiscovery::Independent
            }
            ExprKind::Prefix {
                op: veln_ast::PrefixOp::Negate,
                expr,
            } => self.entry_discovery(expr),
            ExprKind::Binary {
                op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide,
                left,
                right,
            } => self
                .entry_discovery(left)
                .combine(self.entry_discovery(right)),
            _ => leaf_discovery,
        }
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

// A detached shape query may read fixed inputs, call them, and check a local
// block in its own source order. It must not depend on an *external* first
// capture to legalize a declaration, or register a nested cleanup. Those leaves
// stay on the source-ordered fallback, even if all their types are fixed.
//
// Fixed-input eligibility is separately frozen by collect at region entry.
// This guard proves capture independence, not invocation admission: real
// checking still visits every argument and publishes every reference itself.
pub(crate) fn capture_independent_numeric_leaf(
    expr: &Expr,
    mut local: impl FnMut(&str) -> bool,
) -> bool {
    #[cfg(test)]
    record_numeric_reference_work();
    match &expr.kind {
        ExprKind::NamePath { .. } => true,
        ExprKind::FieldAccess { base, .. } => capture_independent_numeric_leaf(base, local),
        ExprKind::Call { .. }
        | ExprKind::Begin { .. }
        | ExprKind::BranchBody { .. }
        | ExprKind::If { .. }
        | ExprKind::Match { .. }
        | ExprKind::Prefix { .. }
        | ExprKind::Binary { .. } => {
            // Branches use the same scoped proof as blocks, including every
            // condition/scrutinee, arm pattern and body (not only the result
            // expressions). Fresh arm bindings/refinements live in the query's
            // detached snapshot; collisions with outer names or nested cleanup
            // registration still require source-ordered discovery.
            !crate::types::numeric_shape_requires_scoped_discovery(expr, &mut local)
        }
        _ => false,
    }
}

#[cfg(test)]
mod entry_discovery_tests {
    use super::EntryDiscovery::{Independent, Ineligible, SourceOrdered};

    #[test]
    fn ineligible_inputs_dominate_ordered_discovery_and_independent_inputs_are_neutral() {
        for (left, right, expected) in [
            (Independent, Independent, Independent),
            (Independent, SourceOrdered, SourceOrdered),
            (Independent, Ineligible, Ineligible),
            (SourceOrdered, Independent, SourceOrdered),
            (SourceOrdered, SourceOrdered, SourceOrdered),
            (SourceOrdered, Ineligible, Ineligible),
            (Ineligible, Independent, Ineligible),
            (Ineligible, SourceOrdered, Ineligible),
            (Ineligible, Ineligible, Ineligible),
        ] {
            assert_eq!(left.combine(right), expected);
        }
    }

    #[test]
    fn discovery_composition_does_not_depend_on_arithmetic_tree_grouping() {
        let states = [Independent, SourceOrdered, Ineligible];
        for left in states {
            for middle in states {
                for right in states {
                    assert_eq!(
                        left.combine(middle).combine(right),
                        left.combine(middle.combine(right))
                    );
                }
            }
        }
    }
}
