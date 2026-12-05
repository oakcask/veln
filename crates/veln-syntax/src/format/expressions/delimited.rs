use super::*;

pub(super) fn format_parenthesized_expr_args(
    args: &[Expr],
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    format_delimited_subjects(
        args.iter()
            .map(|arg| (format_expr_at_indent_ctx(arg, indent, comments), &arg.span)),
        indent,
        comments,
        "(",
        ")",
        true,
    )
}

fn format_delimited_subjects<'a>(
    subjects: impl ExactSizeIterator<Item = (String, &'a veln_source::SourceSpan)>,
    indent: usize,
    comments: Option<&LineComments>,
    open: &str,
    close: &str,
    break_before_close_for_final_comment: bool,
) -> String {
    let subjects = subjects.collect::<Vec<_>>();
    let subject_count = subjects.len();
    let mut rendered = String::from(open);
    let mut needs_inline_space = false;
    for (index, (subject, _)) in subjects.iter().enumerate() {
        if needs_inline_space {
            rendered.push(' ');
        }
        rendered.push_str(subject);
        let is_last = index + 1 == subject_count;
        if !is_last {
            rendered.push(',');
        }

        let trailing = take_delimited_subject_comments(&subjects, index, comments);
        if is_last && (!break_before_close_for_final_comment || trailing.is_empty()) {
            rendered.push_str(close);
        }
        if !trailing.is_empty() {
            for comment in trailing {
                rendered.push_str("  ");
                rendered.push_str(&comment);
            }
            if !is_last {
                rendered.push('\n');
                push_indent(&mut rendered, indent + 1);
            } else if break_before_close_for_final_comment {
                rendered.push('\n');
                push_indent(&mut rendered, indent);
                rendered.push_str(close.trim_start());
            }
            needs_inline_space = false;
        } else {
            needs_inline_space = index + 1 < subject_count;
        }
    }
    if subject_count == 0 {
        rendered.push_str(close);
    }
    rendered
}

fn take_delimited_subject_comments(
    subjects: &[(String, &veln_source::SourceSpan)],
    index: usize,
    comments: Option<&LineComments>,
) -> Vec<String> {
    let Some(comments) = comments else {
        return Vec::new();
    };
    let span = subjects[index].1;
    if let Some((_, next_span)) = subjects.get(index + 1) {
        comments.take_after_in_range(span.start.offset, next_span.start.offset)
    } else {
        let mut trailing = comments.take_after_in_range(span.start.offset, span.end.offset);
        trailing.extend(comments.take_after_separator(span));
        trailing
    }
}

pub(super) fn format_record_expr(
    fields: &[crate::RecordField],
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    if fields.is_empty() {
        return "{}".to_string();
    }
    format_delimited_subjects(
        fields.iter().map(|field| {
            (
                format!(
                    "{}: {}",
                    field.name,
                    format_expr_at_indent_ctx(&field.expr, indent, comments)
                ),
                &field.span,
            )
        }),
        indent,
        comments,
        "{ ",
        " }",
        true,
    )
}

pub(super) fn format_dict_expr(
    entries: &[crate::DictEntry],
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    format_delimited_subjects(
        entries.iter().map(|entry| {
            (
                format!(
                    "{}: {}",
                    format_expr_at_indent_ctx(&entry.key, indent, comments),
                    format_expr_at_indent_ctx(&entry.value, indent, comments)
                ),
                &entry.span,
            )
        }),
        indent,
        comments,
        "{ ",
        " }",
        true,
    )
}

pub(super) fn format_list_expr(
    items: &[Expr],
    indent: usize,
    comments: Option<&LineComments>,
) -> String {
    format_delimited_subjects(
        items.iter().map(|item| {
            (
                format_expr_at_indent_ctx(item, indent, comments),
                &item.span,
            )
        }),
        indent,
        comments,
        "[",
        "]",
        true,
    )
}
