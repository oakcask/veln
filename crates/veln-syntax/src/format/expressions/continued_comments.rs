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
        // `begin` and terminated handlers stop at the ownership boundaries
        // above. All remaining aggregate children have following parent syntax.
        _ => expr.for_each_child(&mut |child| visit(child, true)),
    }
}

pub(super) fn expr_end_line(expr: &Expr) -> usize {
    if expr.span.end.column == 1 {
        expr.span.end.line.saturating_sub(1)
    } else {
        expr.span.end.line
    }
}
