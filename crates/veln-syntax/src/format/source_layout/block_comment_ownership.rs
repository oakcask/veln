use super::LineComments;

#[derive(Default)]
struct RetainedCommentOwners {
    regions: std::collections::BTreeMap<usize, usize>,
    leading_boundaries: std::collections::BTreeSet<usize>,
    trailing_owners: std::collections::BTreeSet<usize>,
}

impl RetainedCommentOwners {
    fn contains_region(&self, owner: &usize) -> bool {
        self.regions
            .range(..=*owner)
            .next_back()
            .is_some_and(|(_, end)| owner < end)
    }
}

impl LineComments {
    pub(in super::super) fn record_commented_block_migration(&self) {
        self.migrated_commented_block.set(true);
    }

    pub(in super::super) fn has_commented_block_migration(&self) -> bool {
        self.migrated_commented_block.get()
    }

    pub(in super::super) fn block_chain_comments_have_retained_owners<'a>(
        &self,
        chain: &veln_source::SourceSpan,
        block: &veln_source::SourceSpan,
        body: &[crate::BodyLine],
        terminal_handler: Option<&veln_source::SourceSpan>,
        entries: impl Iterator<Item = &'a crate::HandlerEntry>,
    ) -> bool {
        if !self.body_comments_have_retained_renderers(body) {
            return false;
        }
        let mut retained = RetainedCommentOwners::default();
        // Authorize body regions only after checking their nested renderers.
        retained
            .regions
            .insert(block.start.offset, block.end.offset);
        for entry in entries {
            self.collect_retained_entry_comments(entry, &mut retained);
        }
        let terminal_end = terminal_handler.and_then(|handler| {
            self.end_token_offsets
                .range(handler.start.offset..handler.end.offset)
                .next_back()
        });
        // An existing block retains its with/end boundaries. A terminal
        // begin loses both delimiters: even leading comments on its end
        // must not become comments on the new handler's with.
        let leading_boundary = |owner: &usize| {
            terminal_handler.is_some()
                && (*owner == block.end.offset || Some(owner) == terminal_end)
        };
        // Delimiter-owned comments are not reassigned to a body or context
        // expression. Retention is lossless even for nested grouping pairs.
        !self.grouping_delimiter_owns_comment_in_span(chain)
            && self
                .leading_owner_offsets
                .range(chain.start.offset..chain.end.offset)
                .all(|owner| {
                    retained.contains_region(owner)
                        || retained.leading_boundaries.contains(owner)
                        || leading_boundary(owner)
                })
            // A token may own both a leading and a trailing comment. Check
            // trailing owners independently so an allowed leading comment
            // cannot authorize an unsupported trailing name/delimiter comment.
            && self
                .owner_start_by_end
                .range(chain.start.offset..=chain.end.offset)
                .all(|(_, owner)| {
                    retained.contains_region(owner) || retained.trailing_owners.contains(owner)
                })
    }

    fn body_comments_have_retained_renderers(&self, body: &[crate::BodyLine]) -> bool {
        body.iter().all(|line| match line {
            crate::BodyLine::Let { expr, .. } | crate::BodyLine::Expr { expr, .. } => {
                self.expr_comments_have_retained_renderers(expr)
            }
            crate::BodyLine::Defer { body, .. } => self.body_comments_have_retained_renderers(body),
        })
    }

    fn expr_comments_have_retained_renderers(&self, expr: &crate::Expr) -> bool {
        if !self.has_comment_in_span(&expr.span) {
            return true;
        }
        // Conditional rendering does not consume branch-leading or boundary
        // comments at their subjects. A surrounding body region must not let
        // those comments escape to the enclosing block's line fallback.
        !matches!(expr.kind, crate::ExprKind::If { .. })
            && !expr.any_child(&mut |child| !self.expr_comments_have_retained_renderers(child))
    }

    fn collect_retained_entry_comments(
        &self,
        entry: &crate::HandlerEntry,
        retained: &mut RetainedCommentOwners,
    ) {
        // Entry names and argument delimiters are reconstructed, not copied:
        // only entry-leading and entry-end/comma comments have dedicated
        // rendering paths outside the context expressions.
        retained.leading_boundaries.insert(entry.span.start.offset);
        self.collect_completed_expression_owners(entry.span.end.offset, retained);
        for arg in &entry.args {
            self.collect_retained_context_regions(arg, retained);
            self.collect_completed_expression_owners(arg.span.end.offset, retained);
        }
    }

    fn collect_completed_expression_owners(
        &self,
        end: usize,
        retained: &mut RetainedCommentOwners,
    ) {
        retained
            .trailing_owners
            .extend(self.owner_start_by_end.get(&end).copied());
        retained
            .trailing_owners
            .extend(self.separator_owner_by_preceding_end.get(&end).copied());
    }

    fn collect_retained_context_regions(
        &self,
        expr: &crate::Expr,
        retained: &mut RetainedCommentOwners,
    ) {
        if !self.has_comment_in_span(&expr.span) {
            return;
        }
        // Delimited argument rendering consumes completed argument/comma
        // comments, not arbitrary comments inside that argument. Retained
        // begin contexts have their own header/body/closing renderer, even
        // when nested in a call. Do not authorize a whole argument span:
        // unrendered name or delimiter comments could escape to line fallback.
        if let crate::ExprKind::Begin { body, block_span } = &expr.kind {
            // Cleanup rendering uses the expression's start/end lines for
            // boundary comments. Grouping can move those lines away from the
            // actual begin/end; do not let argument fallback reassign them.
            if self.code_offsets.get(&expr.span.start.offset) != Some(&crate::TokenKind::Begin)
                || !self.body_comments_have_retained_renderers(body)
            {
                return;
            }
            retained
                .regions
                .insert(block_span.start.offset, block_span.end.offset);
            retained.leading_boundaries.insert(block_span.end.offset);
            retained.trailing_owners.insert(expr.span.start.offset);
        } else {
            expr.for_each_child(&mut |child| {
                self.collect_retained_context_regions(child, retained);
            });
        }
    }
}
