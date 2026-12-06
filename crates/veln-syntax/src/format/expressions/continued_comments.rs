use super::*;
use crate::ExprChildren;

pub(super) fn take_continued_begin_comments(
    expr: &Expr,
    has_continuation: bool,
    comments: &LineComments,
    continued_comments: &mut Vec<String>,
) {
    take_continued_begin_comments_in_subject(
        expr,
        has_continuation,
        &expr.span,
        false,
        comments,
        continued_comments,
    );
}

pub(super) fn take_continued_handler_context_comments(
    expr: &Expr,
    comments: &LineComments,
    continued_comments: &mut Vec<String>,
) {
    take_continued_begin_comments_in_subject(
        expr,
        true,
        &expr.span,
        true,
        comments,
        continued_comments,
    );
}

fn take_continued_begin_comments_in_subject(
    expr: &Expr,
    has_continuation: bool,
    subject: &veln_source::SourceSpan,
    preserve_context_owners: bool,
    comments: &LineComments,
    continued_comments: &mut Vec<String>,
) {
    if matches!(expr.kind, ExprKind::Begin { .. }) {
        if has_continuation {
            if preserve_context_owners {
                // Handler arguments have dedicated renderers for completed
                // calls and nested entries. Only the begin's actual end token
                // may move into the enclosing handler entry's continuation.
                continued_comments.extend(comments.take_after_last_end_in_span(&expr.span));
            } else {
                continued_comments
                    .extend(comments.take_after_line_in_span(expr_end_line(expr), subject));
            }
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

    take_continued_child_comments(
        expr,
        has_continuation,
        subject,
        preserve_context_owners,
        comments,
        continued_comments,
    );
}

fn take_continued_child_comments(
    expr: &Expr,
    has_continuation: bool,
    subject: &veln_source::SourceSpan,
    preserve_context_owners: bool,
    comments: &LineComments,
    continued_comments: &mut Vec<String>,
) {
    let mut visit = |child: &Expr, parent_emits_after_child: bool| {
        take_continued_begin_comments_in_subject(
            child,
            has_continuation || parent_emits_after_child,
            subject,
            preserve_context_owners,
            comments,
            continued_comments,
        );
    };
    match expr.children() {
        // Conditional children are independent expression subjects. Their own
        // renderers collect continuations within each condition/branch, rather
        // than moving a branch's begin-end comment past the conditional end.
        ExprChildren::None | ExprChildren::BeginBody(_) | ExprChildren::If { .. } => {}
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
