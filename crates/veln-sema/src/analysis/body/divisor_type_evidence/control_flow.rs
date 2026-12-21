use super::*;
use veln_ast::IfBranch;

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
                else_branch: None,
            } => self.implicit_unit_result(condition, then_branch, else_if_branches),
            ExprKind::If {
                then_branch,
                else_if_branches,
                else_branch: Some(alternative),
                ..
            } => self.join_branch_results(
                std::iter::once(then_branch.as_ref())
                    .chain(else_if_branches.iter().map(|branch| &branch.expr))
                    .chain(std::iter::once(alternative.as_ref())),
                adts,
            ),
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

    fn implicit_unit_result(
        &self,
        condition: &Expr,
        then_branch: &Expr,
        else_if_branches: &[IfBranch],
    ) -> Evidence {
        // Every written guard and branch must independently meet the no-else rule.
        let branch_has_unit = |guard, branch| {
            self.get(guard).ty() == Some(&Type::bool())
                && self.get(branch).ty() == Some(&Type::unit())
        };
        if branch_has_unit(condition, then_branch)
            && else_if_branches
                .iter()
                .all(|branch| branch_has_unit(&branch.condition, &branch.expr))
        {
            Evidence::Typed(Type::unit())
        } else {
            Evidence::Missing
        }
    }
}
