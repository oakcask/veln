use super::super::cleanup::push_cleanup_body_lines;
use super::super::match_formatting::{
    format_match_expr_preserving_delimiters, push_commented_match_preserving_delimiters,
};
use super::*;

pub(super) fn commented_chain_preserves_continuation_ownership(
    expr: &Expr,
    comments: &LineComments,
) -> bool {
    let chain = direct_handle_chain(expr);
    if let Some(DirectHandleChain::Block {
        body,
        levels,
        block,
    }) = &chain
    {
        // Keep entry/context comments out of the enclosing continuation. The
        // block-chain renderer consumes them with the entries it moves.
        return !comments.separator_owns_comment_after_span(&expr.span)
            && comments.block_chain_comments_have_retained_owners(
                &expr.span,
                block.block_span,
                body,
                block.handler_span,
                handle_chain_entries(levels),
            );
    }
    // Avoid rendering a mixed chain's body speculatively when it has no
    // comments. That body can contain more chains across call boundaries.
    let Some(DirectHandleChain::Expression { body, levels, kind }) = chain else {
        return false;
    };
    if matches!(body.kind, ExprKind::If { .. }) {
        return !comments.separator_owns_comment_after_span(&expr.span)
            && comments.if_chain_comments_have_retained_owners(
                &expr.span,
                body,
                handle_chain_entries(&levels),
            );
    }
    if matches!(body.kind, ExprKind::Match { .. }) && levels.len() >= 2 {
        return !comments.separator_owns_comment_after_span(&expr.span)
            && comments.match_chain_comments_have_retained_owners(
                &expr.span,
                body,
                handle_chain_entries(&levels),
            );
    }
    // An ordinary single short form without its own comments stays short.
    // Its multiline children must not collect a later sibling's line comment.
    // No speculative body rendering is needed to establish that boundary.
    if matches!(kind, HandleChainKind::SingleShort) && !comments.has_comment_in_span(&expr.span) {
        return commented_direct_handle_chain_is_structurally_eligible(body, &levels);
    }
    (matches!(kind, HandleChainKind::Short) || comments.has_comment_in_span(&expr.span))
        && commented_direct_handle_chain_is_structurally_eligible(body, &levels)
        && commented_direct_handle_chain_has_unambiguous_ownership(
            expr,
            body,
            &levels,
            &format_expr_at_indent_ctx(body, 0, None),
            comments,
        )
}

#[derive(Clone, Copy)]
enum HandleChainKind {
    Short,
    SingleShort,
    Mixed,
}

struct HandleChainLevel<'a> {
    entries: &'a [HandlerEntry],
    terminated: bool,
}

enum DirectHandleChain<'a> {
    Expression {
        body: &'a Expr,
        levels: Vec<HandleChainLevel<'a>>,
        kind: HandleChainKind,
    },
    Block {
        body: &'a [BodyLine],
        levels: Vec<HandleChainLevel<'a>>,
        block: HandleChainBlock<'a>,
    },
}

struct HandleChainBlock<'a> {
    block_span: &'a veln_source::SourceSpan,
    // Only an existing handler block retains its closing boundary comments.
    handler_span: Option<&'a veln_source::SourceSpan>,
}

fn handle_chain_entries<'a>(
    levels: &'a [HandleChainLevel<'a>],
) -> impl DoubleEndedIterator<Item = &'a HandlerEntry> {
    levels.iter().flat_map(|level| level.entries)
}

fn commented_direct_handle_chain_is_structurally_eligible(
    body: &Expr,
    levels: &[HandleChainLevel<'_>],
) -> bool {
    !levels.is_empty()
        && !matches!(
            body.kind,
            ExprKind::Begin { .. } | ExprKind::Match { .. } | ExprKind::If { .. }
        )
}

fn commented_direct_handle_chain_has_unambiguous_ownership(
    expr: &Expr,
    body: &Expr,
    levels: &[HandleChainLevel<'_>],
    formatted_body: &str,
    comments: &LineComments,
) -> bool {
    let subjects = std::iter::once(body.span.clone())
        .chain(handle_chain_entries(levels).map(|entry| entry.span.clone()));
    !(comments.grouping_delimiter_owns_comment_in_span(&body.span)
        && comments.removed_grouping_delimiter_owns_comment(&body.span, formatted_body))
        && comments.comments_in_span_are_owned_by_subjects(&expr.span, subjects)
}

pub(super) fn format_direct_handle_chain(
    expr: &Expr,
    indent: usize,
    comments: Option<&LineComments>,
) -> Option<String> {
    let chain = direct_handle_chain(expr)?;
    #[cfg(test)]
    if matches!(
        chain,
        DirectHandleChain::Expression {
            kind: HandleChainKind::Mixed,
            ..
        }
    ) {
        super::super::record_mixed_handle_chain_candidate();
    }

    match chain {
        DirectHandleChain::Expression { body, levels, kind } => {
            format_expression_handle_chain(expr, body, &levels, kind, indent, comments)
        }
        DirectHandleChain::Block {
            body,
            levels,
            block,
        } => {
            if let Some(comments) = comments
                && comments.has_comment_in_span_or_separator(&expr.span)
            {
                return format_commented_block_handle_chain(
                    expr, body, &levels, block, indent, comments,
                );
            }
            Some(format_flattened_block_handle_chain(body, &levels, indent))
        }
    }
}

fn format_expression_handle_chain(
    expr: &Expr,
    body: &Expr,
    levels: &[HandleChainLevel<'_>],
    kind: HandleChainKind,
    indent: usize,
    comments: Option<&LineComments>,
) -> Option<String> {
    if matches!(body.kind, ExprKind::If { .. })
        && let Some(comments) = comments
        && comments.has_comment_in_span_or_separator(&expr.span)
    {
        return format_commented_if_handle_chain(expr, body, levels, indent, comments);
    }
    if matches!(body.kind, ExprKind::Match { .. })
        && levels.len() >= 2
        && let Some(comments) = comments
        && comments.has_comment_in_span_or_separator(&expr.span)
    {
        return format_commented_match_handle_chain(expr, body, levels, indent, comments);
    }
    if matches!(kind, HandleChainKind::Mixed | HandleChainKind::SingleShort)
        && commented_direct_handle_chain_is_structurally_eligible(body, levels)
        && let Some(comments) = comments
        && comments.separator_owns_comment_after_span(&expr.span)
    {
        // Removing an enclosing final comma would make its comment look like
        // an entry comment on the next pass, possibly triggering single-short
        // migration. Keep its original owner instead.
        comments.force_lossless_preservation();
        return None;
    }
    if let Some(comments) = comments
        && comments.has_comment_in_span(&expr.span)
    {
        return format_commented_direct_handle_chain(expr, body, levels, indent, comments);
    }
    if comments.is_some_and(|comments| comments.has_comment_in_span_or_separator(&expr.span)) {
        return None;
    }
    format_comment_free_handle_chain(body, levels, kind, indent)
}

fn format_commented_if_handle_chain(
    expr: &Expr,
    body: &Expr,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
    comments: &LineComments,
) -> Option<String> {
    if comments.separator_owns_comment_after_span(&expr.span)
        || !comments.if_chain_comments_have_retained_owners(
            &expr.span,
            body,
            handle_chain_entries(levels),
        )
    {
        comments.force_lossless_preservation();
        return None;
    }
    let mut text = String::from("handle\n");
    super::commented_if::push_commented_if(&mut text, body, indent + 1, comments);
    text.push('\n');
    push_indent(&mut text, indent);
    text.push_str("with\n");
    format_handler_entries(
        &mut text,
        handle_chain_entries(levels),
        indent,
        Some(comments),
    );
    push_indent(&mut text, indent);
    text.push_str("end");
    comments.record_commented_block_migration();
    Some(text)
}

fn format_commented_match_handle_chain(
    expr: &Expr,
    body: &Expr,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
    comments: &LineComments,
) -> Option<String> {
    if comments.separator_owns_comment_after_span(&expr.span)
        || !comments.match_chain_comments_have_retained_owners(
            &expr.span,
            body,
            handle_chain_entries(levels),
        )
    {
        comments.force_lossless_preservation();
        return None;
    }
    let mut text = String::from("handle\n");
    push_commented_match_preserving_delimiters(
        &mut text,
        body,
        indent + 1,
        comments,
        &|child, child_indent| format_expr_at_indent_ctx(child, child_indent, Some(comments)),
    );
    text.push('\n');
    push_indent(&mut text, indent);
    text.push_str("with\n");
    format_handler_entries(
        &mut text,
        handle_chain_entries(levels),
        indent,
        Some(comments),
    );
    push_indent(&mut text, indent);
    text.push_str("end");
    comments.record_commented_block_migration();
    Some(text)
}

fn format_commented_block_handle_chain(
    expr: &Expr,
    body: &[BodyLine],
    levels: &[HandleChainLevel<'_>],
    block: HandleChainBlock<'_>,
    indent: usize,
    comments: &LineComments,
) -> Option<String> {
    if comments.separator_owns_comment_after_span(&expr.span)
        || !comments.block_chain_comments_have_retained_owners(
            &expr.span,
            block.block_span,
            body,
            block.handler_span,
            handle_chain_entries(levels),
        )
    {
        comments.force_lossless_preservation();
        return None;
    }
    let mut text = String::from("handle");
    handlers::format_terminated_block_handle_body(
        &mut text,
        body,
        block.block_span,
        indent,
        Some(comments),
    );
    // Take the end's leading comments before visiting moved entries:
    // an outer short entry can share the source line of that end.
    let mut closing_comments = String::new();
    if let Some(handler_span) = block.handler_span {
        let last_entry = handle_chain_entries(levels).next_back()?;
        comments.emit_before_first_after(
            span_end_line(&last_entry.span),
            span_end_line(handler_span),
            &mut closing_comments,
            indent + 1,
        );
    }
    format_handler_entries(
        &mut text,
        handle_chain_entries(levels),
        indent,
        Some(comments),
    );
    text.push_str(&closing_comments);
    push_indent(&mut text, indent);
    text.push_str("end");
    comments.record_commented_block_migration();
    Some(text)
}

fn format_comment_free_handle_chain(
    body: &Expr,
    levels: &[HandleChainLevel<'_>],
    kind: HandleChainKind,
    indent: usize,
) -> Option<String> {
    // Keep a comment-free single form short. Render without the enclosing
    // comment map so a multiline child cannot consume a sibling's comment.
    if matches!(kind, HandleChainKind::SingleShort) {
        return Some(format_retained_mixed_handle_chain(
            format_expr_at_indent_ctx(body, indent, None),
            levels,
            indent,
        ));
    }
    if let ExprKind::Match { scrutinee, arms } = &body.kind {
        let formatted_match = format_match_expr_preserving_delimiters(
            scrutinee,
            arms,
            indent + 1,
            &|child, child_indent| format_expr_at_indent_ctx(child, child_indent, None),
        );
        return Some(format_flattened_delimited_handle_chain(
            &formatted_match,
            levels,
            indent,
        ));
    }
    if let ExprKind::If {
        condition,
        then_branch,
        else_if_branches,
        else_branch,
    } = &body.kind
    {
        let formatted_if = format_if_expr(
            condition,
            then_branch,
            else_if_branches,
            else_branch,
            indent + 1,
            None,
        );
        return Some(format_flattened_delimited_handle_chain(
            &formatted_if,
            levels,
            indent,
        ));
    }

    let body_indent = match kind {
        HandleChainKind::Short | HandleChainKind::SingleShort => indent + 1,
        HandleChainKind::Mixed => indent,
    };
    let formatted_body = format_expr_at_indent_ctx(body, body_indent, None);
    if !formatted_body.contains('\n') {
        return Some(format_flattened_short_handle_chain(
            &formatted_body,
            levels,
            indent,
        ));
    }

    match kind {
        HandleChainKind::Short | HandleChainKind::SingleShort => Some(
            format_retained_short_handle_chain(formatted_body, levels, indent),
        ),
        HandleChainKind::Mixed => Some(format_retained_mixed_handle_chain(
            formatted_body,
            levels,
            indent,
        )),
    }
}

fn format_commented_direct_handle_chain(
    expr: &Expr,
    body: &Expr,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
    comments: &LineComments,
) -> Option<String> {
    if !commented_direct_handle_chain_is_structurally_eligible(body, levels) {
        return None;
    }

    let formatted_body = format_expr_at_indent_ctx(body, indent, None);
    if !commented_direct_handle_chain_has_unambiguous_ownership(
        expr,
        body,
        levels,
        &formatted_body,
        comments,
    ) {
        comments.force_lossless_preservation();
        return None;
    }

    Some(format_flattened_commented_expression_handle_chain(
        &formatted_body,
        body,
        &body.span,
        levels,
        indent,
        comments,
    ))
}

fn format_flattened_commented_expression_handle_chain(
    formatted_body: &str,
    body: &Expr,
    body_span: &veln_source::SourceSpan,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
    comments: &LineComments,
) -> String {
    let body_comments = comments.take_after_subject_end(body_span);
    let mut text = if body_comments.is_empty() {
        format!("handle {formatted_body} with\n")
    } else {
        let grouped_body = if formatted_body.contains('\n') {
            format_expr_at_indent_ctx(body, indent + 1, None)
        } else {
            formatted_body.to_string()
        };
        let mut text = format!("handle ({grouped_body}");
        for comment in body_comments {
            text.push_str("  ");
            text.push_str(&comment);
        }
        text.push('\n');
        push_indent(&mut text, indent);
        text.push_str(") with\n");
        text
    };
    format_migrated_commented_handler_entries(&mut text, levels, indent, comments);
    push_indent(&mut text, indent);
    text.push_str("end");
    text
}

fn format_migrated_commented_handler_entries(
    text: &mut String,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
    comments: &LineComments,
) {
    let mut entries = levels
        .iter()
        .flat_map(|level| {
            level
                .entries
                .iter()
                .map(move |entry| (entry, level.terminated))
        })
        .peekable();
    while let Some((entry, terminated)) = entries.next() {
        let mut trailing_comments = comments.take_after_subject_end(&entry.span);
        if terminated {
            trailing_comments.extend(comments.take_after_separator(&entry.span));
        }
        push_indent(text, indent + 1);
        text.push_str(&format_handler_entry(entry, indent, None));
        if entries.peek().is_some() {
            text.push(',');
        }
        for comment in trailing_comments {
            text.push_str("  ");
            text.push_str(&comment);
        }
        text.push('\n');
    }
}

fn format_flattened_delimited_handle_chain(
    formatted_body: &str,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
) -> String {
    let mut text = String::from("handle\n");
    push_indent(&mut text, indent + 1);
    text.push_str(formatted_body);
    text.push('\n');
    push_indent(&mut text, indent);
    text.push_str("with\n");
    format_handler_entries(&mut text, handle_chain_entries(levels), indent, None);
    push_indent(&mut text, indent);
    text.push_str("end");
    text
}

fn format_retained_mixed_handle_chain(
    formatted_body: String,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
) -> String {
    let mut text = formatted_body;
    for level in levels.iter().rev() {
        if level.terminated {
            let mut retained = format!("handle {text} with\n");
            format_handler_entries(&mut retained, level.entries.iter(), indent, None);
            push_indent(&mut retained, indent);
            retained.push_str("end");
            text = retained;
        } else {
            let entry = level
                .entries
                .first()
                .expect("unterminated handle must have one handler entry");
            let args = format_parenthesized_expr_args(&entry.args, indent, None);
            text = format!("handle {text} with {}{args}", entry.handler.join("::"));
        }
    }
    text
}

fn direct_handle_chain(expr: &Expr) -> Option<DirectHandleChain<'_>> {
    enum TerminalBody<'a> {
        Expression(&'a Expr),
        Block(&'a [BodyLine], HandleChainBlock<'a>),
    }

    let mut current = expr;
    let mut levels = Vec::new();
    let mut saw_short = false;
    let mut saw_terminated = false;

    let body = loop {
        match &current.kind {
            ExprKind::Handle {
                body: HandleBody::Expression(body),
                entries: current_entries,
                terminated,
            } => {
                if !terminated && current_entries.len() != 1 {
                    return None;
                }
                saw_short |= !terminated;
                saw_terminated |= *terminated;
                levels.push(HandleChainLevel {
                    entries: current_entries,
                    terminated: *terminated,
                });
                current = body;
            }
            ExprKind::Handle {
                body: HandleBody::Block { body, block_span },
                entries: current_entries,
                terminated: true,
            } if !levels.is_empty() => {
                levels.push(HandleChainLevel {
                    entries: current_entries,
                    terminated: true,
                });
                break TerminalBody::Block(
                    body,
                    HandleChainBlock {
                        block_span,
                        handler_span: Some(&current.span),
                    },
                );
            }
            ExprKind::Begin { body, block_span } if levels.len() >= 2 => {
                break TerminalBody::Block(
                    body,
                    HandleChainBlock {
                        block_span,
                        handler_span: None,
                    },
                );
            }
            ExprKind::Handle { .. } | ExprKind::Begin { .. } => return None,
            _ => break TerminalBody::Expression(current),
        }
    };

    match body {
        TerminalBody::Block(body, block) => Some(DirectHandleChain::Block {
            body,
            levels,
            block,
        }),
        TerminalBody::Expression(body) => {
            let kind = if saw_short && saw_terminated {
                HandleChainKind::Mixed
            } else if (saw_short && levels.len() >= 2)
                || (matches!(body.kind, ExprKind::If { .. }) && !levels.is_empty())
            {
                HandleChainKind::Short
            } else if saw_short && levels.len() == 1 {
                HandleChainKind::SingleShort
            } else {
                return None;
            };
            Some(DirectHandleChain::Expression { body, levels, kind })
        }
    }
}

fn format_flattened_block_handle_chain(
    body: &[BodyLine],
    levels: &[HandleChainLevel<'_>],
    indent: usize,
) -> String {
    let mut text = String::from("handle\n");
    push_cleanup_body_lines(&mut text, body, indent + 1, None, &format_expr_at_indent);
    push_indent(&mut text, indent);
    text.push_str("with\n");
    format_handler_entries(&mut text, handle_chain_entries(levels), indent, None);
    push_indent(&mut text, indent);
    text.push_str("end");
    text
}

fn format_flattened_short_handle_chain(
    formatted_body: &str,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
) -> String {
    let mut text = format!("handle {formatted_body} with\n");
    format_handler_entries(&mut text, handle_chain_entries(levels), indent, None);
    push_indent(&mut text, indent);
    text.push_str("end");
    text
}

fn format_retained_short_handle_chain(
    formatted_body: String,
    levels: &[HandleChainLevel<'_>],
    indent: usize,
) -> String {
    let mut text = String::from("handle (\n");
    push_indent(&mut text, indent + 1);
    for _ in &levels[1..] {
        text.push_str("handle ");
    }
    text.push_str(&formatted_body);
    for entry in handle_chain_entries(&levels[1..]).rev() {
        text.push_str(" with ");
        text.push_str(&format_handler_entry(entry, indent, None));
    }
    text.push('\n');
    push_indent(&mut text, indent);
    text.push_str(") with ");
    text.push_str(&format_handler_entry(&levels[0].entries[0], indent, None));
    text
}
