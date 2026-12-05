use super::*;
use crate::ExprChildren;

pub(super) fn take_continued_begin_comments(
    expr: &Expr,
    has_continuation: bool,
    comments: &LineComments,
    continued_comments: &mut Vec<String>,
) {
    if matches!(expr.kind, ExprKind::Begin { .. }) {
        if has_continuation {
            continued_comments.extend(comments.take_after(expr_end_line(expr)));
        }
        return;
    }

    if matches!(
        expr.kind,
        ExprKind::Handle {
            terminated: true,
            ..
        }
    ) {
        return;
    }

    if commented_chain_preserves_continuation_ownership(expr, comments) {
        return;
    }

    take_continued_child_comments(expr, has_continuation, comments, continued_comments);
}

fn take_continued_child_comments(
    expr: &Expr,
    has_continuation: bool,
    comments: &LineComments,
    continued_comments: &mut Vec<String>,
) {
    let mut visit = |child: &Expr, parent_emits_after_child: bool| {
        take_continued_begin_comments(
            child,
            has_continuation || parent_emits_after_child,
            comments,
            continued_comments,
        );
    };
    match expr.children() {
        ExprChildren::None | ExprChildren::BeginBody(_) => {}
        ExprChildren::One {
            child,
            followed_by_parent_syntax,
        } => visit(child, followed_by_parent_syntax),
        ExprChildren::Pair {
            first,
            first_followed_by_parent_syntax,
            second,
            second_followed_by_parent_syntax,
        } => {
            visit(first, first_followed_by_parent_syntax);
            visit(second, second_followed_by_parent_syntax);
        }
        ExprChildren::Slice(children) => {
            for child in children {
                visit(child, true);
            }
        }
        ExprChildren::HeadAndSlice(head, children) => {
            visit(head, true);
            for child in children {
                visit(child, true);
            }
        }
        ExprChildren::Handle(body, entries) => {
            visit_handled_body(body, &mut visit);
            if matches!(
                expr.kind,
                ExprKind::Handle {
                    terminated: false,
                    ..
                }
            ) {
                for entry in entries {
                    for arg in &entry.args {
                        visit(arg, true);
                    }
                }
            }
        }
        ExprChildren::Record(fields) => {
            for field in fields {
                visit(&field.expr, true);
            }
        }
        ExprChildren::Dict(entries) => {
            for entry in entries {
                visit(&entry.key, true);
                visit(&entry.value, true);
            }
        }
        ExprChildren::Match(scrutinee, arms) => {
            visit(scrutinee, true);
            for arm in arms {
                visit(&arm.expr, true);
            }
        }
        ExprChildren::If {
            condition,
            then_branch,
            else_if_branches,
            else_branch,
        } => {
            visit(condition, true);
            visit(then_branch, true);
            for branch in else_if_branches {
                visit(&branch.condition, true);
                visit(&branch.expr, true);
            }
            visit(else_branch, true);
        }
    }
}

pub(super) fn expr_end_line(expr: &Expr) -> usize {
    if expr.span.end.column == 1 {
        expr.span.end.line.saturating_sub(1)
    } else {
        expr.span.end.line
    }
}

fn visit_handled_body(body: &HandleBody, visit: &mut impl FnMut(&Expr, bool)) {
    match body {
        HandleBody::Expression(expr) => visit(expr, true),
        HandleBody::Block { body, .. } => {
            for line in body {
                if let BodyLine::Let { expr, .. } | BodyLine::Expr { expr, .. } = line {
                    visit(expr, true);
                }
            }
        }
    }
}
