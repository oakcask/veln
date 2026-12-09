use super::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

// Capture is a lexical reference fact, not tentative type completion. Subset
// queries share a declaration's first capture position, even for rejected
// instances. New declarations (including replacements) get separate cells.
#[derive(Default)]
pub(super) struct DeferCaptures {
    pub(super) revision: Rc<Cell<usize>>,
    captured: Vec<Rc<Cell<Option<usize>>>>,
    boundaries: Vec<usize>,
    let_sites: Rc<RefCell<LetSites>>,
}

#[derive(Default)]
struct LetSites {
    bodies: BTreeSet<veln_ast::NodeId>,
    publish_offsets: BTreeMap<veln_ast::NodeId, usize>,
}

// One body's numeric operator probes share lexical capture facts, but never
// monotype completion. Keys are declaration identities, never remapped subset indices.
#[derive(Default)]
pub(crate) struct NumericShapeCaptures {
    captured: BTreeMap<crate::semantic_model::BindingIdentity, Rc<Cell<Option<usize>>>>,
    revision: Rc<Cell<usize>>,
}

impl DeferCaptures {
    // Body probes have disposable type graphs. A capture found in the first
    // operand must still authorize a later operand's legal shadow, and its
    // source position must not authorize an earlier duplicate on retry.
    pub(super) fn from_snapshot(
        captured: Vec<(crate::semantic_model::BindingIdentity, Option<usize>)>,
        boundaries: Vec<usize>,
        context: &mut NumericShapeCaptures,
    ) -> Self {
        Self {
            revision: context.revision.clone(),
            captured: captured
                .into_iter()
                .map(|(index, at)| {
                    let cell = context
                        .captured
                        .entry(index)
                        .or_insert_with(|| Rc::new(Cell::new(None)));
                    let merged = match (cell.get(), at) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                    if merged != cell.get() {
                        cell.set(merged);
                        context.revision.set(context.revision.get() + 1);
                    }
                    cell.clone()
                })
                .collect(),
            boundaries,
            let_sites: Default::default(),
        }
    }

    pub(super) fn push(&mut self) {
        self.captured.push(Rc::new(Cell::new(None)));
    }

    pub(super) fn truncate(&mut self, len: usize) {
        self.captured.truncate(len);
    }

    // The subset indices are sorted by lexical binding index, not by name.
    pub(super) fn capture(&self, indices: &[usize]) -> Self {
        Self {
            revision: self.revision.clone(),
            captured: indices
                .iter()
                .map(|&index| Rc::clone(&self.captured[index]))
                .collect(),
            boundaries: self
                .boundaries
                .iter()
                .map(|&boundary| indices.partition_point(|&index| index < boundary))
                .collect(),
            let_sites: Rc::clone(&self.let_sites),
        }
    }

    // Index only this body's direct statements, once. Nested bodies register
    // when visited. Pattern names become visible after the whole initializer,
    // including references it made from nested deferred computations.
    pub(super) fn prepare_body(&self, body: &[BodyLine]) {
        fn pattern_sites(pattern: &Pattern, end: usize, sites: &mut LetSites) {
            match &pattern.kind {
                PatternKind::Binding(_) => {
                    sites.publish_offsets.insert(pattern.node_id, end);
                }
                PatternKind::Record(fields) => {
                    for field in fields {
                        pattern_sites(&field.pattern, end, sites);
                    }
                }
                PatternKind::Constructor { args, .. } => {
                    for arg in args {
                        pattern_sites(arg, end, sites);
                    }
                }
                _ => {}
            }
        }
        let Some(first) = body.first() else { return };
        let mut sites = self.let_sites.borrow_mut();
        if !sites.bodies.insert(first.node_id) {
            return;
        }
        for line in body {
            if let BodyLineKind::Let { pattern, expr, .. } = &line.kind {
                pattern_sites(pattern, expr.span.end.offset, &mut sites);
            }
        }
    }
}

impl PrivateBindings {
    // Independent numeric-leaf discovery must not publish a first capture
    // before source-order checking reaches it. Ordinary scoped fallback shares
    // those cells; only the stable leaf's disposable snapshot detaches them.
    pub(crate) fn detach_numeric_shape_captures(&mut self) {
        self.numeric_revision += 1;
        self.defer_captures.revision = Default::default();
        self.defer_captures.captured = self
            .defer_captures
            .captured
            .iter()
            .map(|at| {
                #[cfg(test)]
                crate::operator_rules::record_numeric_capture_work();
                Rc::new(Cell::new(at.get()))
            })
            .collect();
        // The queried expression indexes its own bodies on entry. Do not copy
        // the enclosing function's unrelated statement index per leaf.
        self.defer_captures.let_sites = Default::default();
    }

    pub(crate) fn prepare_defer_body(&self, body: &[BodyLine]) {
        self.defer_captures.prepare_body(body);
    }

    pub(crate) fn begin_defer_capture(&mut self) {
        self.numeric_revision += 1;
        self.defer_captures.boundaries.push(self.len());
    }

    pub(crate) fn end_defer_capture(&mut self) {
        self.numeric_revision += 1;
        self.defer_captures
            .boundaries
            .pop()
            .expect("private defer capture boundary");
    }

    pub(in crate::types) fn defer_capture_position(&self, index: usize) -> Option<usize> {
        self.defer_captures.captured[index].get()
    }

    #[cfg(test)]
    pub(crate) fn is_defer_captured(&self, index: usize) -> bool {
        self.defer_capture_position(index).is_some()
    }

    pub(in crate::types) fn defer_capture_boundary(&self) -> Option<usize> {
        self.defer_captures.boundaries.last().copied()
    }

    #[cfg(test)]
    pub(crate) fn can_bind_let_name(&self, name: &str) -> bool {
        self.visible_index(name)
            .is_none_or(|index| self.is_defer_captured(index))
    }

    pub(crate) fn can_bind_let_pattern(&self, name: &str, pattern: &Pattern) -> bool {
        self.visible_index(name).is_none_or(|index| {
            let publish = self
                .defer_captures
                .let_sites
                .borrow()
                .publish_offsets
                .get(&pattern.node_id)
                .copied()
                .unwrap_or(pattern.span.end.offset);
            self.defer_capture_position(index)
                .is_some_and(|capture| capture < publish)
        })
    }

    // Call selection can bypass the ordinary name query or fail before checking
    // arguments. Pipeline callee resolution also precedes its piped argument's
    // check, even though that argument is written first.
    pub(crate) fn record_defer_reference(&self, expr: &Expr) {
        if let ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } = &expr.kind {
            self.defer_captures.prepare_body(body);
        }
        let Some(boundary) = self.defer_capture_boundary() else {
            return;
        };
        let path = match &expr.kind {
            ExprKind::Call { callee, .. } => callee.callee_name_path(),
            ExprKind::Binary {
                op: veln_ast::BinaryOp::PipeGreater,
                right,
                ..
            } => match &right.kind {
                ExprKind::Call { callee, .. }
                    if matches!(callee.kind, ExprKind::NamePath { .. }) =>
                {
                    callee.callee_name_path()
                }
                _ => None,
            },
            _ => expr.callee_name_path(),
        };
        if let Some([name]) = path
            && let Some(index) = self.visible_index(name)
            && index < boundary
        {
            let captured = &self.defer_captures.captured[index];
            let next = Some(captured.get().map_or(expr.span.start.offset, |previous| {
                previous.min(expr.span.start.offset)
            }));
            if next != captured.get() {
                captured.set(next);
                self.defer_captures
                    .revision
                    .set(self.defer_captures.revision.get() + 1);
            }
        }
    }
}
