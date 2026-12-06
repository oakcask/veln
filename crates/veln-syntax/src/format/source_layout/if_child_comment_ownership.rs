use super::{LineComments, span_end_line};
use crate::{BodyLine, Expr, ExprKind, HandleBody};
use veln_source::SourceSpan;

impl LineComments {
    pub(in super::super) fn if_children_have_scoped_line_comments(&self, expr: &Expr) -> bool {
        // Check the ordinary child renderers before the dedicated conditional
        // renderer shares its comment map with them. Use immutable source
        // owners, not the remaining comments: earlier rendering can consume
        // comments, but cannot make an unsafe source boundary safe.
        !expr.any_child(&mut |child| !self.if_child_has_scoped_line_comments(child))
    }

    pub(super) fn if_entry_contexts_have_scoped_line_comments(
        &self,
        entry: &crate::HandlerEntry,
    ) -> bool {
        // Entry arguments are siblings of the handled conditional, not its
        // children. Validate each renderer's full subtree against immutable
        // owners before any argument consumes the shared comment map.
        entry
            .args
            .iter()
            .all(|arg| self.if_child_has_scoped_line_comments(arg))
    }

    fn if_child_has_scoped_line_comments(&self, expr: &Expr) -> bool {
        match &expr.kind {
            // Every conditional now validates at its own renderer boundary.
            // Stop here rather than rechecking the complete nested subtree at
            // each ancestor; a child failure still preserves the whole file.
            ExprKind::If { .. } => true,
            // The ordinary match renderer does not emit header/arm comments
            // at their source subjects. Do not let the conditional renderer
            // collect them at the child's end instead. A comment-free match
            // remains eligible for ordinary formatting and rewrites.
            ExprKind::Match { .. } => !self.has_comment_in_span(&expr.span),
            ExprKind::BranchBody { body, .. } => self.body_has_scoped_line_comments(body, true),
            ExprKind::Begin { body, .. } => self.cleanup_has_scoped_line_comments(body, &expr.span),
            ExprKind::Handle {
                body: HandleBody::Block { body, .. },
                entries,
                ..
            } => {
                // A sole match/if uses a delimiter-preserving renderer rather
                // than the ordinary cleanup body-line renderer.
                let dedicated_body = matches!(body.as_slice(), [BodyLine::Expr { expr, .. }]
                    if matches!(expr.kind, ExprKind::If { .. } | ExprKind::Match { .. }));
                self.body_has_scoped_line_comments(body, !dedicated_body)
                    && entries.iter().all(|entry| {
                        entry
                            .args
                            .iter()
                            .all(|arg| self.if_child_has_scoped_line_comments(arg))
                    })
            }
            _ => !expr.any_child(&mut |child| !self.if_child_has_scoped_line_comments(child)),
        }
    }

    fn cleanup_has_scoped_line_comments(&self, body: &[BodyLine], span: &SourceSpan) -> bool {
        // Cleanup headers emit by line, but only the opening keyword owns a
        // header comment. Its body and closing end are distinct subjects even
        // when they occur on that same physical line.
        self.line_comment_is_in_range(span.start.line, span.start.offset, span.start.offset + 1)
            && self.body_has_scoped_line_comments(body, true)
    }

    fn body_has_scoped_line_comments(&self, body: &[BodyLine], emits_by_line: bool) -> bool {
        body.iter().all(|line| {
            let span = match line {
                BodyLine::Let { span, .. }
                | BodyLine::Expr { span, .. }
                | BodyLine::Defer { span, .. } => span,
            };
            // Only the boundary lines can have owners outside this body line's
            // span. Interior source lines are wholly inside it. The cleanup
            // closing-end renderer is already offset-scoped.
            (!emits_by_line
                || (self.line_comment_is_in_range(
                    span.start.line,
                    span.start.offset,
                    span.end.offset,
                ) && self.line_comment_is_in_range(
                    span_end_line(span),
                    span.start.offset,
                    span.end.offset,
                )))
                && match line {
                    BodyLine::Let { expr, .. } | BodyLine::Expr { expr, .. } => {
                        self.if_child_has_scoped_line_comments(expr)
                    }
                    BodyLine::Defer {
                        form: crate::DeferForm::Expression,
                        body,
                        ..
                    } => self.body_has_scoped_line_comments(body, false),
                    BodyLine::Defer { body, span, .. } => {
                        self.cleanup_has_scoped_line_comments(body, span)
                    }
                }
        })
    }

    fn line_comment_is_in_range(&self, line: usize, start: usize, end: usize) -> bool {
        self.trailing_owner_by_line
            .get(&line)
            .is_none_or(|owner| start <= *owner && *owner < end)
    }
}
