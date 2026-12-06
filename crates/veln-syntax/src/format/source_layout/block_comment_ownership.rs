use super::LineComments;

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
        terminal_handler: Option<&veln_source::SourceSpan>,
        entries: impl Iterator<Item = &'a crate::HandlerEntry>,
    ) -> bool {
        // Body lines retain their own renderer.
        // Entry names and argument delimiters are reconstructed, not copied:
        // only entry-leading and entry-end/comma comments have dedicated
        // rendering paths outside the context expressions.
        let mut regions = std::collections::BTreeMap::new();
        regions.insert(block.start.offset, block.end.offset);
        let mut leading_entry_and_context_boundaries = std::collections::BTreeSet::new();
        let mut trailing_entry_and_context_owners = std::collections::BTreeSet::new();
        for entry in entries {
            leading_entry_and_context_boundaries.insert(entry.span.start.offset);
            trailing_entry_and_context_owners
                .extend(self.owner_start_by_end.get(&entry.span.end.offset).copied());
            trailing_entry_and_context_owners.extend(
                self.separator_owner_by_preceding_end
                    .get(&entry.span.end.offset)
                    .copied(),
            );
            for arg in &entry.args {
                self.collect_retained_context_regions(
                    arg,
                    &mut regions,
                    &mut leading_entry_and_context_boundaries,
                    &mut trailing_entry_and_context_owners,
                );
                trailing_entry_and_context_owners
                    .extend(self.owner_start_by_end.get(&arg.span.end.offset).copied());
                trailing_entry_and_context_owners.extend(
                    self.separator_owner_by_preceding_end
                        .get(&arg.span.end.offset)
                        .copied(),
                );
            }
        }
        let retained_region = |owner: &usize| {
            regions
                .range(..=*owner)
                .next_back()
                .is_some_and(|(_, end)| owner < end)
        };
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
                    retained_region(owner)
                        || leading_entry_and_context_boundaries.contains(owner)
                        || leading_boundary(owner)
                })
            // A token may own both a leading and a trailing comment. Check
            // trailing owners independently so an allowed leading comment
            // cannot authorize an unsupported trailing name/delimiter comment.
            && self
                .owner_start_by_end
                .range(chain.start.offset..=chain.end.offset)
                .all(|(_, owner)| {
                    retained_region(owner) || trailing_entry_and_context_owners.contains(owner)
                })
    }

    fn collect_retained_context_regions(
        &self,
        expr: &crate::Expr,
        regions: &mut std::collections::BTreeMap<usize, usize>,
        leading_boundaries: &mut std::collections::BTreeSet<usize>,
        trailing_owners: &mut std::collections::BTreeSet<usize>,
    ) {
        if !self.has_comment_in_span(&expr.span) {
            return;
        }
        // Delimited argument rendering consumes completed argument/comma
        // comments, not arbitrary comments inside that argument. Retained
        // begin contexts have their own header/body/closing renderer, even
        // when nested in a call. Do not authorize a whole argument span:
        // unrendered name or delimiter comments could escape to line fallback.
        if let crate::ExprKind::Begin { block_span, .. } = &expr.kind {
            // Cleanup rendering uses the expression's start/end lines for
            // boundary comments. Grouping can move those lines away from the
            // actual begin/end; do not let argument fallback reassign them.
            if self.code_offsets.get(&expr.span.start.offset) != Some(&crate::TokenKind::Begin) {
                return;
            }
            regions.insert(block_span.start.offset, block_span.end.offset);
            leading_boundaries.insert(block_span.end.offset);
            trailing_owners.insert(expr.span.start.offset);
        } else {
            expr.for_each_child(&mut |child| {
                self.collect_retained_context_regions(
                    child,
                    regions,
                    leading_boundaries,
                    trailing_owners,
                );
            });
        }
    }
}
