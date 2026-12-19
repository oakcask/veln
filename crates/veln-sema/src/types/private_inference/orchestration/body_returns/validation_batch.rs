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
        // Index possible omitted-result reads once, including branches that
        // the current inference sweep has not selected. An opaque body or a
        // potential refusal blocks only itself and its possible readers.
        let mut unsafe_bodies = BTreeSet::new();
        let mut readers = BTreeMap::<_, BTreeSet<_>>::new();
        let mut eligible = BTreeSet::new();
        for (&index, function) in &bodies.omitted {
            let mut integers = ConstantIntegers::default();
            let mut covered = allowed.contains(&index);
            let result = scan_body(&function.body, &mut |expr| {
                if let ExprKind::Binary { op, right, .. } = &expr.kind
                    && integers.is_zero_divisor(*op, right)
                {
                    return ControlFlow::Break(());
                }
                checked_reads(expr, function, bodies, snapshot, |key| {
                    if let Some(&owner) = bodies.reads.omitted().get(key) {
                        readers.entry(owner).or_default().insert(index);
                    }
                    covered &= bodies.reads.covers(
                        key,
                        index,
                        &state.dependents,
                        &state.parameter_dependents,
                    );
                })
            });
            let already_refused = private_function_key(function)
                .and_then(|key| snapshot.signatures.get(&key))
                .is_some_and(|signature| signature.refused_divisor_return);
            if result.is_break() || already_refused {
                unsafe_bodies.insert(index);
            } else if covered {
                eligible.insert(index);
            }
        }
        let unsafe_closure = return_dependent_closure(&unsafe_bodies, &readers);
        eligible.retain(|index| !unsafe_closure.contains(index));
        #[cfg(test)]
        bodies.reads.assert_no_pending_reads();
        Self {
            eligible,
            pending: BTreeSet::new(),
        }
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

fn checked_reads(
    expr: &Expr,
    function: &Function,
    bodies: &BodyReturnPass<'_>,
    snapshot: &SignatureSnapshot,
    mut read: impl FnMut(&FunctionKey),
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
            read(&key);
            if let Some(signature) = private_bare_function_lookup(
                name,
                function.module_name.as_deref(),
                function.package_name.as_deref(),
                &bodies.uses,
                &snapshot.signatures,
            )
            .found()
            {
                let declaration = signature.declaration();
                read(&signature_key(declaration));
                if declaration.refused_divisor_return {
                    return ControlFlow::Break(());
                }
            }
        }
        ExprKind::Call { callee, .. } if matches!(callee.kind, ExprKind::NamePath { .. }) => {}
        ExprKind::Binary { op, .. } if *op != veln_ast::BinaryOp::PipeGreater => {}
        ExprKind::Prefix { .. }
        | ExprKind::If { .. }
        | ExprKind::Match { .. }
        | ExprKind::Record(_)
        | ExprKind::Begin { .. }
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
        // Match patterns only test values or resolve constructors in the
        // fixed ADT registry. Include the scrutinee and every arm (and any
        // nested conditional guards), whether inference reached them or not.
        expr.for_each_child(&mut |child| exprs.push(child));
    }
    ControlFlow::Continue(())
}
