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
                else_branch,
            } => self.conditional_result(
                condition,
                then_branch,
                else_if_branches,
                else_branch.as_deref(),
                adts,
            ),
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                // Arm results do not certify the scrutinee's type rule. A
                // typed but refused dividend is different from a recovery type.
                if !self
                    .get(scrutinee)
                    .established_type()
                    .is_some_and(|ty| crate::semantic_model::type_is_ground(&ty))
                {
                    return Evidence::Missing;
                }
                self.join_branch_results(arms.iter().map(|arm| &arm.expr), adts)
            }
            _ => unreachable!("expected a block or branches with a result"),
        }
    }

    fn conditional_result(
        &self,
        condition: &Expr,
        then_branch: &Expr,
        else_if_branches: &[IfBranch],
        alternative: Option<&Expr>,
        adts: &AdtRegistry,
    ) -> Evidence {
        // A well-typed guard still supplies Bool if evaluation was refused.
        let guards = std::iter::once(condition)
            .chain(else_if_branches.iter().map(|branch| &branch.condition));
        if !self.all_results_have_type(guards, &Type::bool()) {
            return Evidence::Missing;
        }
        let branches =
            std::iter::once(then_branch).chain(else_if_branches.iter().map(|branch| &branch.expr));
        if let Some(alternative) = alternative {
            self.join_branch_results(branches.chain(std::iter::once(alternative)), adts)
        } else if self.all_results_have_type(branches, &Type::unit()) {
            Evidence::Typed(Type::unit())
        } else {
            Evidence::Missing
        }
    }

    fn all_results_have_type<'a>(
        &self,
        mut expressions: impl Iterator<Item = &'a Expr>,
        expected: &Type,
    ) -> bool {
        expressions.all(|expr| self.get(expr).ty() == Some(expected))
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
