use crate::{BodyLine, Expr, ExprChildren, HandleBody, HandlerEntry, IfBranch};

impl Expr {
    /// Visits immediate expression children in source order, without recursing.
    /// Body-line structure inside `begin` expressions is transparent to the visitor.
    pub fn for_each_child<'a>(&'a self, visitor: &mut impl FnMut(&'a Expr)) {
        self.any_child(&mut |child| {
            visitor(child);
            false
        });
    }

    pub(crate) fn any_child<'a>(&'a self, predicate: &mut impl FnMut(&'a Expr) -> bool) -> bool {
        match self.children() {
            ExprChildren::None => false,
            ExprChildren::One { child, .. } => predicate(child),
            ExprChildren::Pair { first, second, .. } => predicate(first) || predicate(second),
            ExprChildren::Slice(children) => children.iter().any(predicate),
            ExprChildren::HeadAndSlice(head, children) => {
                predicate(head) || children.iter().any(predicate)
            }
            ExprChildren::Handle(body, entries) => handle_children_any(body, entries, predicate),
            ExprChildren::Record(fields) => fields.iter().any(|field| predicate(&field.expr)),
            ExprChildren::Dict(entries) => entries
                .iter()
                .any(|entry| predicate(&entry.key) || predicate(&entry.value)),
            ExprChildren::Match(scrutinee, arms) => {
                predicate(scrutinee) || arms.iter().any(|arm| predicate(&arm.expr))
            }
            ExprChildren::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
            } => if_children_any(
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                predicate,
            ),
            ExprChildren::BeginBody(body) => body_exprs_any(body, predicate),
        }
    }
}

fn body_exprs_any<'a>(body: &'a [BodyLine], predicate: &mut impl FnMut(&'a Expr) -> bool) -> bool {
    body.iter().any(|line| match line {
        BodyLine::Let { expr, .. } | BodyLine::Expr { expr, .. } => predicate(expr),
        BodyLine::Defer { body, .. } => body_exprs_any(body, predicate),
    })
}

fn handle_children_any<'a>(
    body: &'a HandleBody,
    entries: &'a [HandlerEntry],
    predicate: &mut impl FnMut(&'a Expr) -> bool,
) -> bool {
    let body_has = match body {
        HandleBody::Expression(expr) => predicate(expr),
        HandleBody::Block { body, .. } => body_exprs_any(body, predicate),
    };
    body_has
        || entries
            .iter()
            .any(|entry| entry.args.iter().any(&mut *predicate))
}

fn if_children_any<'a>(
    condition: &'a Expr,
    then_branch: &'a Expr,
    else_if_branches: &'a [IfBranch],
    else_branch: Option<&'a Expr>,
    predicate: &mut impl FnMut(&'a Expr) -> bool,
) -> bool {
    predicate(condition)
        || predicate(then_branch)
        || else_if_branches
            .iter()
            .any(|branch| predicate(&branch.condition) || predicate(&branch.expr))
        || else_branch.is_some_and(predicate)
}
