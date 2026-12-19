use super::*;
use crate::operator_rules::ConstantIntegers;
use std::ops::ControlFlow;

// Positive return inference still runs on every sweep. For an already exposed
// candidate, revalidation can only withdraw its result, add read edges, or
// update its wait flag. Coalesce those checks when the body view has no source
// of a new divisor refusal and all of the candidate's possible reads are known.
pub(super) struct ValidationBatch {
    eligible: BTreeSet<usize>,
    pending: BTreeSet<usize>,
}

impl ValidationBatch {
    pub(super) fn new(
        bodies: &BodyReturnPass<'_>,
        snapshot: &SignatureSnapshot,
        state: &BodyReturnState,
        allowed: &BTreeSet<usize>,
    ) -> Self {
        let mut batch = Self {
            eligible: BTreeSet::new(),
            pending: BTreeSet::new(),
        };
        if snapshot
            .signatures
            .values()
            .any(|signature| signature.declaration().refused_divisor_return)
            || bodies.omitted.values().any(|function| {
                let mut integers = ConstantIntegers::default();
                scan_body(&function.body, &mut |expr| {
                    if let ExprKind::Binary { op, right, .. } = &expr.kind
                        && integers.is_zero_divisor(*op, right)
                    {
                        return ControlFlow::Break(());
                    }
                    ControlFlow::Continue(())
                })
                .is_break()
            })
        {
            return batch;
        }
        for &index in allowed {
            let function = bodies.omitted[&index];
            if scan_body(&function.body, &mut |expr| {
                checked_read(expr, function, index, bodies, snapshot, state)
            })
            .is_continue()
            {
                batch.eligible.insert(index);
            }
        }
        #[cfg(test)]
        bodies.reads.assert_no_pending_reads();
        batch
    }

    pub(super) fn queue(&mut self, rechecks: &mut BTreeSet<usize>) {
        rechecks.retain(|index| {
            if self.eligible.contains(index) {
                self.pending.insert(*index);
                false
            } else {
                true
            }
        });
    }

    pub(super) fn take(&mut self) -> BTreeSet<usize> {
        std::mem::take(&mut self.pending)
    }
}

fn checked_read(
    expr: &Expr,
    function: &Function,
    index: usize,
    bodies: &BodyReturnPass<'_>,
    snapshot: &SignatureSnapshot,
    state: &BodyReturnState,
) -> ControlFlow<()> {
    match &expr.kind {
        ExprKind::NamePath { segments, .. } => {
            let [name] = segments.as_slice() else {
                return ControlFlow::Break(());
            };
            // Count each bare name as a possible declaration read even if a
            // local shadows it. Local function aliases can only refer to a
            // declaration named elsewhere in this restricted expression tree.
            let key = (
                function.package_name.clone(),
                function.module_name.clone(),
                name.clone(),
            );
            let covers = |key: &FunctionKey| {
                bodies
                    .reads
                    .covers(key, index, &state.dependents, &state.parameter_dependents)
            };
            if !covers(&key)
                || private_bare_function_lookup(
                    name,
                    function.module_name.as_deref(),
                    function.package_name.as_deref(),
                    &bodies.uses,
                    &snapshot.signatures,
                )
                .found()
                .is_some_and(|signature| !covers(&signature_key(signature.declaration())))
            {
                return ControlFlow::Break(());
            }
        }
        ExprKind::Call { callee, .. } if matches!(callee.kind, ExprKind::NamePath { .. }) => {}
        ExprKind::Binary { op, .. } if *op != veln_ast::BinaryOp::PipeGreater => {}
        ExprKind::Prefix { .. }
        | ExprKind::If { .. }
        | ExprKind::BranchBody { .. }
        | ExprKind::IntLiteral(_)
        | ExprKind::FloatLiteral { .. }
        | ExprKind::BoolLiteral(_)
        | ExprKind::StringLiteral(_)
        | ExprKind::Unit => {}
        _ => return ControlFlow::Break(()),
    }
    ControlFlow::Continue(())
}

fn scan_body(
    body: &[BodyLine],
    visit: &mut impl FnMut(&Expr) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let mut bodies = vec![body];
    let mut exprs = Vec::new();
    while let Some(body) = bodies.pop() {
        for line in body {
            match &line.kind {
                BodyLineKind::Let { expr, .. } | BodyLineKind::Expr { expr } => exprs.push(expr),
                BodyLineKind::Defer { body, .. } => bodies.push(body),
            }
        }
    }
    while let Some(expr) = exprs.pop() {
        visit(expr)?;
        expr.for_each_child(&mut |child| exprs.push(child));
    }
    ControlFlow::Continue(())
}
