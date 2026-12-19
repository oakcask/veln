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
        // A field name is not a declaration read. scan_body visits the base
        // to check its reads and any possible divisor refusal.
        ExprKind::FieldAccess { .. } => {}
        ExprKind::Prefix { .. }
        | ExprKind::If { .. }
        | ExprKind::Match { .. }
        | ExprKind::List(_)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TypeEnvironment;
    use std::fmt::Write as _;
    use veln_source::SourceFile;

    #[test]
    fn list_and_field_children_gate_only_their_dependent_validation_rechecks() {
        let cases = [
            ("unrelated", "[1, 2]", true),
            ("covered_nonzero", "[1, known() / 1]", true),
            ("covered_zero", "[1, known() / 0]", false),
            ("covered_unsafe_read", "[1, guarded()]", false),
            ("uncovered_read", "[1, known()]", false),
            ("field_without_read", "{value: 1}.value", true),
            ("list_field_without_read", "[{value: 1}.value]", true),
            ("field_covered_read", "{value: known()}.value", true),
            ("field_uncovered_read", "{value: known()}.value", false),
            (
                "field_covered_unsafe_read",
                "{value: guarded()}.value",
                false,
            ),
            ("field_zero_in_base", "{value: 1 / 0}.value", false),
        ];
        let (module, environment, functions) = trial_before_divisor_refusal(&cases);
        let index = |name: &str| {
            functions
                .iter()
                .position(|signature| signature.name == name)
                .unwrap()
        };
        let state = BodyReturnState {
            dependents: BTreeMap::from([
                (
                    index("known"),
                    BTreeSet::from([
                        index("covered_nonzero"),
                        index("covered_zero"),
                        index("field_covered_read"),
                    ]),
                ),
                (
                    index("guarded"),
                    BTreeSet::from([
                        index("covered_unsafe_read"),
                        index("field_covered_unsafe_read"),
                    ]),
                ),
            ]),
            ..BodyReturnState::default()
        };
        let pass = BodyReturnPass::new(&module, &functions, &environment.adts).unwrap();
        let snapshot = pass.snapshot(&module, &functions, &Arc::default());
        let allowed = cases.iter().map(|(name, ..)| index(name)).collect();
        let mut batch = ValidationBatch::new(&pass, &snapshot, &state, &allowed);
        let mut immediate = allowed;
        batch.queue(&mut immediate);
        let deferred = batch.take();
        assert_deferred_cases(&cases, &deferred, index);
    }

    fn trial_before_divisor_refusal(
        cases: &[(&str, &str, bool)],
    ) -> (SurfaceModule, TypeEnvironment, Vec<FunctionSignature>) {
        let mut text = String::from("fn known()\n  1\nend\nfn guarded()\n  1 / 0\nend\n");
        for &(name, initializer, _) in cases {
            writeln!(text, "fn {name}()\n  let _ = {initializer}\n  ()\nend").unwrap();
        }
        let parsed = veln_syntax::parse(&SourceFile::new("main.veln", text));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let environment = TypeEnvironment::from_module(&module);
        let functions = module
            .functions
            .iter()
            .map(|function| {
                let mut signature = environment
                    .function(function.name.as_deref().unwrap())
                    .unwrap()
                    .clone();
                // Classify the trial before any divisor refusal was discovered.
                signature.refused_divisor_return = false;
                signature
            })
            .collect::<Vec<_>>();
        (module, environment, functions)
    }

    fn assert_deferred_cases(
        cases: &[(&str, &str, bool)],
        deferred: &BTreeSet<usize>,
        index: impl Fn(&str) -> usize,
    ) {
        let failures = cases
            .iter()
            .filter_map(|&(name, initializer, expected)| {
                let was_deferred = deferred.contains(&index(name));
                (was_deferred != expected).then(|| {
                    format!(
                        "{name}: {initializer} expected deferred={expected}, got {was_deferred}"
                    )
                })
            })
            .collect::<Vec<_>>();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
