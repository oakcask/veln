use super::*;

// Conditions and branches are independent comment subjects, including when
// the complete conditional is embedded in a call or a short defer operand.
pub(super) fn push_commented_if(
    text: &mut String,
    expr: &Expr,
    indent: usize,
    comments: &LineComments,
    standalone: bool,
) {
    let ExprKind::If {
        condition,
        then_branch,
        else_if_branches,
        else_branch,
    } = &expr.kind
    else {
        unreachable!("terminal conditional renderer requires an if");
    };
    if !comments.if_children_have_scoped_line_comments(expr) {
        // Even an authorized owner can be taken too early by a child's legacy
        // line-based renderer. Preserve the whole file rather than render a
        // safe suffix or silently reassign that comment to a branch value.
        comments.force_lossless_preservation();
        return;
    }
    let mut preceding_end = expr.span.start.offset;
    for (index, (condition, branch)) in std::iter::once((condition.as_ref(), then_branch.as_ref()))
        .chain(
            else_if_branches
                .iter()
                .map(|branch| (&branch.condition, &branch.expr)),
        )
        .enumerate()
    {
        comments.emit_before_in_range(preceding_end, condition.span.start.offset, text, indent);
        if index > 0 || standalone {
            push_indent(text, indent);
        }
        text.push_str(if index == 0 { "if " } else { "else if " });
        push_child(text, condition, indent, comments);
        push_branch(text, branch, indent + 1, comments);
        preceding_end = branch.span.end.offset;
    }
    if let Some(else_branch) = else_branch {
        comments.emit_before_in_range(preceding_end, else_branch.span.start.offset, text, indent);
        push_indent(text, indent);
        text.push_str("else");
        for comment in comments.take_after_in_range(preceding_end, else_branch.span.start.offset) {
            text.push_str("  ");
            text.push_str(&comment);
        }
        text.push('\n');
        push_branch(text, else_branch, indent + 1, comments);
        preceding_end = else_branch.span.end.offset;
    }
    push_conditional_end(text, expr, preceding_end, indent, comments, standalone);
}

fn push_conditional_end(
    text: &mut String,
    expr: &Expr,
    preceding_end: usize,
    indent: usize,
    comments: &LineComments,
    standalone: bool,
) {
    comments.emit_before_in_range(preceding_end, expr.span.end.offset, text, indent);
    push_indent(text, indent);
    text.push_str("end");
    // Embedded expressions leave the final delimiter's comment to their
    // caller, which may still need to emit a closing parenthesis or comma.
    if standalone {
        for comment in comments.take_after_last_end_in_span(&expr.span) {
            text.push_str("  ");
            text.push_str(&comment);
        }
    }
}

fn push_branch(text: &mut String, expr: &Expr, indent: usize, comments: &LineComments) {
    comments.emit_before(expr.span.start.line, text, indent);
    push_indent(text, indent);
    push_child(text, expr, indent, comments);
}

fn push_child(text: &mut String, expr: &Expr, indent: usize, comments: &LineComments) {
    text.push_str(&format_expr_at_indent_with_comments(expr, indent, comments));
    for comment in comments.take_after_in_span_or_separator(&expr.span) {
        text.push_str("  ");
        text.push_str(&comment);
    }
    text.push('\n');
}
