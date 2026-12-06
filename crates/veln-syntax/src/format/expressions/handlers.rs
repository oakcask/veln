use super::super::cleanup::push_cleanup_body_lines;
use super::super::match_formatting::{
    format_match_expr_preserving_delimiters, push_commented_match_preserving_delimiters,
};
use super::*;

pub(super) fn format_handle_expr(
    expr: &Expr,
    body: &HandleBody,
    entries: &[HandlerEntry],
    terminated: bool,
    indent: usize,
    comments: Option<&LineComments>,
    allow_handle_chain_migration: bool,
) -> String {
    if let Some(comments) = comments
        && (!comments.match_block_comments_have_retained_owners(expr)
            || !comments.if_block_comments_have_retained_owners(expr))
    {
        comments.force_lossless_preservation();
    }
    if allow_handle_chain_migration
        && let Some(formatted) = format_direct_handle_chain(expr, indent, comments)
    {
        return formatted;
    }

    if !terminated {
        return format_unterminated_handle(body, entries, indent, comments);
    }

    let body_group_comments = take_handle_body_group_comments(body, indent, comments);
    let header_trailing_comments = match (body, entries.first(), comments) {
        (HandleBody::Expression(body), Some(first_entry), Some(comments)) => {
            comments.take_after_in_range(body.span.end.offset, first_entry.span.start.offset)
        }
        _ => Vec::new(),
    };
    let mut text = String::from("handle");
    format_terminated_handle_body(
        &mut text,
        body,
        indent,
        comments,
        &body_group_comments,
        &header_trailing_comments,
    );
    format_handler_entries(&mut text, entries.iter(), indent, comments);
    if let Some(comments) = comments {
        comments.emit_before(expr_end_line(expr), &mut text, indent + 1);
    }
    push_indent(&mut text, indent);
    text.push_str("end");
    text
}

fn take_handle_body_group_comments(
    body: &HandleBody,
    indent: usize,
    comments: Option<&LineComments>,
) -> Vec<String> {
    match (body, comments) {
        (HandleBody::Expression(body), Some(comments)) => {
            let formatted_body = comments
                .grouping_delimiter_owns_comment_in_span(&body.span)
                .then(|| format_expr_at_indent_ctx(body, indent + 1, None));
            if let Some(formatted_body) = formatted_body.as_deref()
                && comments.removed_grouping_delimiter_owns_comment(&body.span, formatted_body)
            {
                comments.force_lossless_preservation();
            }
            comments.take_before_closing_group_comments(
                &body.span,
                formatted_body.as_deref().unwrap_or_default(),
            )
        }
        _ => Vec::new(),
    }
}

fn format_unterminated_handle(
    body: &HandleBody,
    entries: &[HandlerEntry],
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    let HandleBody::Expression(body) = body else {
        unreachable!("unterminated handle must have an expression body");
    };
    let entry = entries
        .first()
        .expect("unterminated handle must have one handler entry");
    let args = format_parenthesized_expr_args(&entry.args, indent, comments);
    let body = format_continued_handle_body(body, indent, comments);
    format!("handle {} with {}{args}", body, entry.handler.join("::"))
}

fn format_continued_handle_body(
    body: &Expr,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    let formatted = format_expr_prec_ctx(body, 0, ExprSide::Root, indent, comments, false);
    let trailing_comments = match (&body.kind, comments) {
        (
            ExprKind::Handle {
                terminated: true, ..
            },
            Some(comments),
        ) => comments.take_after_last_end_in_span(&body.span),
        _ => Vec::new(),
    };
    if trailing_comments.is_empty() {
        return formatted;
    }

    let mut grouped = format!("({formatted}");
    for comment in trailing_comments {
        grouped.push_str("  ");
        grouped.push_str(&comment);
    }
    grouped.push('\n');
    push_indent(&mut grouped, indent);
    grouped.push(')');
    grouped
}

fn format_terminated_handle_body(
    text: &mut String,
    body: &HandleBody,
    indent: usize,
    comments: Option<&LineComments>,
    body_group_comments: &[String],
    header_trailing_comments: &[String],
) {
    match body {
        HandleBody::Expression(body) => format_terminated_expression_handle_body(
            text,
            body,
            indent,
            comments,
            body_group_comments,
            header_trailing_comments,
        ),
        HandleBody::Block { body, block_span } => {
            format_terminated_block_handle_body(text, body, block_span, indent, comments);
        }
    }
}

fn format_terminated_expression_handle_body(
    text: &mut String,
    body: &Expr,
    indent: usize,
    comments: Option<&LineComments>,
    body_group_comments: &[String],
    header_trailing_comments: &[String],
) {
    if !body_group_comments.is_empty() {
        text.push_str(" (");
        text.push_str(&format_expr_prec_ctx(
            body,
            0,
            ExprSide::Root,
            indent + 1,
            comments,
            false,
        ));
        for comment in body_group_comments {
            text.push_str("  ");
            text.push_str(comment);
        }
        text.push('\n');
        push_indent(text, indent);
        text.push_str(") with");
    } else {
        text.push(' ');
        text.push_str(&format_continued_handle_body(body, indent, comments));
        text.push_str(" with");
    }
    for comment in header_trailing_comments {
        text.push_str("  ");
        text.push_str(comment);
    }
    text.push('\n');
}

pub(super) fn format_terminated_block_handle_body(
    text: &mut String,
    body: &[BodyLine],
    block_span: &veln_source::SourceSpan,
    indent: usize,
    comments: Option<&LineComments>,
) {
    text.push('\n');
    if let [BodyLine::Expr { expr, .. }] = body
        && let ExprKind::Match { scrutinee, arms } = &expr.kind
    {
        if let Some(comments) = comments {
            // The enclosing handler checks its full body/entry/context scope;
            // direct-chain migrations have their own full-chain ownership gate.
            push_commented_match_preserving_delimiters(
                text,
                expr,
                indent + 1,
                comments,
                &|child, child_indent| {
                    format_expr_at_indent_ctx(child, child_indent, Some(comments))
                },
            );
        } else {
            push_indent(text, indent + 1);
            text.push_str(&format_match_expr_preserving_delimiters(
                scrutinee,
                arms,
                indent + 1,
                &|child, child_indent| format_expr_at_indent_ctx(child, child_indent, None),
            ));
        }
        text.push('\n');
    } else if let [BodyLine::Expr { expr, .. }] = body
        && matches!(expr.kind, ExprKind::If { .. })
        && let Some(comments) = comments
    {
        super::commented_if::push_commented_if(text, expr, indent + 1, comments);
        text.push('\n');
    } else {
        push_cleanup_body_lines(text, body, indent + 1, comments, &|expr, child_indent| {
            match comments {
                Some(comments) => format_expr_at_indent_with_comments(expr, child_indent, comments),
                None => format_expr_at_indent(expr, child_indent),
            }
        });
    }
    if let Some(comments) = comments {
        comments.emit_before(block_span.end.line, text, indent + 1);
    }
    push_indent(text, indent);
    text.push_str("with\n");
}

pub(super) fn format_handler_entries<'a>(
    text: &mut String,
    entries: impl IntoIterator<Item = &'a HandlerEntry>,
    indent: usize,
    comments: Option<&LineComments>,
) {
    let mut entries = entries.into_iter().peekable();
    while let Some(entry) = entries.next() {
        let trailing_comments = take_handler_entry_trailing_comments(entry, comments);
        let mut line = format_handler_entry(entry, indent, comments);
        if entries.peek().is_some() {
            line.push(',');
        }
        for comment in trailing_comments {
            line.push_str("  ");
            line.push_str(&comment);
        }
        if let Some(comments) = comments {
            comments.emit_before(entry.span.start.line, text, indent + 1);
        }
        // Argument renderers consume context comments, and the entry's end
        // and comma comments were taken by owner above. Do not collect the
        // source line again: a moved entry may share it with a later sibling.
        push_indent(text, indent + 1);
        text.push_str(&line);
        text.push('\n');
    }
}

fn take_handler_entry_trailing_comments(
    entry: &HandlerEntry,
    comments: Option<&LineComments>,
) -> Vec<String> {
    let mut trailing_comments = Vec::new();
    if let Some(comments) = comments {
        for arg in &entry.args {
            super::continued_comments::take_continued_handler_context_comments(
                arg,
                comments,
                &mut trailing_comments,
            );
        }
        trailing_comments.extend(comments.take_after_in_span_or_separator(&entry.span));
    }
    trailing_comments
}

pub(super) fn format_handler_entry(
    entry: &HandlerEntry,
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    let mut line = entry.handler.join("::");
    line.push_str(&format_parenthesized_expr_args(
        &entry.args,
        indent + 1,
        comments,
    ));
    line
}
