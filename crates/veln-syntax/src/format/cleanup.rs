use super::patterns::format_pattern;
use super::source_layout::{LineComments, push_indent, push_source_lines_through, span_end_line};
use super::type_text::canonical_type_text;
use crate::{BodyLine, DeferForm, Expr};

pub(super) fn format_cleanup_region(
    keyword: &str,
    body: &[BodyLine],
    span: &veln_source::SourceSpan,
    indent: usize,
    comments: Option<&LineComments>,
    render_expr: &impl Fn(&Expr, usize) -> String,
) -> String {
    let mut text = keyword.to_string();
    if let Some(comments) = comments {
        comments.emit_after(span.start.line, &mut text);
    }
    text.push('\n');
    push_cleanup_body_lines(&mut text, body, indent + 1, comments, render_expr);
    let end_line = span_end_line(span);
    if let Some(comments) = comments {
        comments.emit_before(end_line, &mut text, indent + 1);
    }
    push_indent(&mut text, indent);
    text.push_str("end");
    if let Some(comments) = comments {
        // A continued block can share its closing line with a later argument.
        // Keep that sibling's comments outside this cleanup region.
        for comment in comments.take_after_line_in_span(end_line, span) {
            text.push_str("  ");
            text.push_str(&comment);
        }
    }
    text
}

pub(super) fn push_cleanup_body_lines(
    text: &mut String,
    body: &[BodyLine],
    indent: usize,
    comments: Option<&LineComments>,
    render_expr: &impl Fn(&Expr, usize) -> String,
) {
    for line in body {
        let content = format_cleanup_body_line_ctx(line, indent, comments, render_expr);
        if let Some(comments) = comments {
            let span = match line {
                BodyLine::Let { span, .. }
                | BodyLine::Expr { span, .. }
                | BodyLine::Defer { span, .. } => span,
            };
            push_source_lines_through(
                text,
                comments,
                span.start.line,
                span_end_line(span),
                indent,
                content,
            );
        } else {
            push_indent(text, indent);
            text.push_str(&content);
            text.push('\n');
        }
    }
}

fn format_cleanup_body_line_ctx(
    line: &BodyLine,
    indent: usize,
    comments: Option<&LineComments>,
    render_expr: &impl Fn(&Expr, usize) -> String,
) -> String {
    match line {
        BodyLine::Let {
            pattern,
            annotation,
            expr,
            ..
        } => {
            let mut text = format!("let {}", format_pattern(pattern));
            if let Some(annotation) = annotation {
                text.push_str(": ");
                text.push_str(&canonical_type_text(annotation));
            }
            text.push_str(" = ");
            text.push_str(&render_expr(expr, indent));
            text
        }
        BodyLine::Expr { expr, .. } => render_expr(expr, indent),
        BodyLine::Defer {
            form, body, span, ..
        } => match form {
            DeferForm::Expression => {
                let [BodyLine::Expr { expr, .. }] = body.as_slice() else {
                    unreachable!("short defer contains exactly one expression");
                };
                format!("defer {}", render_expr(expr, indent))
            }
            DeferForm::Block => {
                format_cleanup_region("defer", body, span, indent, comments, render_expr)
            }
        },
    }
}
