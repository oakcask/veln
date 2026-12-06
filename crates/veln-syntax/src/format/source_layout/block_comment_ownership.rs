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
        entries: impl Iterator<Item = &'a veln_source::SourceSpan>,
    ) -> bool {
        // Body lines and entry internals stay intact. Entries move as units,
        // including their leading comments and comments on their commas.
        let mut regions = std::collections::BTreeMap::new();
        regions.insert(block.start.offset, block.end.offset);
        let mut separators = std::collections::BTreeSet::new();
        for entry in entries {
            regions.insert(entry.start.offset, entry.end.offset);
            separators.extend(
                self.separator_owner_by_preceding_end
                    .get(&entry.end.offset)
                    .copied(),
            );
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
                .all(|owner| retained_region(owner) || leading_boundary(owner))
            && self
                .owner_offsets
                .range(chain.start.offset..chain.end.offset)
                .all(|owner| {
                    retained_region(owner)
                        || separators.contains(owner)
                        || (self.leading_owner_offsets.contains(owner) && leading_boundary(owner))
                })
    }
}
