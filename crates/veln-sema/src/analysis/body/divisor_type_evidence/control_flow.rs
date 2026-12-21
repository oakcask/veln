use super::*;

impl DivisorTypeEvidence {
    pub(super) fn control_flow_result(&self, expr: &Expr, adts: &AdtRegistry) -> Evidence {
        match &expr.kind {
            ExprKind::Begin { body, .. } | ExprKind::BranchBody { body, .. } => match body.last() {
                Some(BodyLine {
                    kind: BodyLineKind::Expr { expr },
                    ..
                }) => self.get(expr),
                _ => Evidence::Typed(Type::unit()),
            },
            ExprKind::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
            } => {
                let mut guards = std::iter::once(condition.as_ref())
                    .chain(else_if_branches.iter().map(|branch| &branch.condition));
                let mut branches = std::iter::once(then_branch.as_ref())
                    .chain(else_if_branches.iter().map(|branch| &branch.expr));
                // Recovery branch types cannot satisfy the guard premise.
                // A well-typed guard still supplies Bool if evaluation was refused.
                if !guards.all(|guard| self.get(guard).ty() == Some(&Type::bool())) {
                    Evidence::Missing
                } else if let Some(alternative) = else_branch {
                    self.join_branch_results(
                        branches.chain(std::iter::once(alternative.as_ref())),
                        adts,
                    )
                } else if branches.all(|branch| self.get(branch).ty() == Some(&Type::unit())) {
                    Evidence::Typed(Type::unit())
                } else {
                    Evidence::Missing
                }
            }
            ExprKind::Match { arms, .. } => {
                self.join_branch_results(arms.iter().map(|arm| &arm.expr), adts)
            }
            _ => unreachable!("expected a block or branches with a result"),
        }
    }

    fn join_branch_results<'a>(
        &self,
        branches: impl Iterator<Item = &'a Expr>,
        adts: &AdtRegistry,
    ) -> Evidence {
        branches
            .map(|branch| self.get(branch))
            .fold(Evidence::Missing, |left, right| left.join(right, adts))
    }
}
