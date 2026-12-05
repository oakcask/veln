struct OwnedTrailingComment {
    source_line: usize,
    text: String,
}

#[derive(Default)]
pub(super) struct TrailingComments {
    by_owner: std::collections::BTreeMap<usize, Vec<OwnedTrailingComment>>,
    owners_by_line: std::collections::BTreeMap<usize, std::collections::BTreeSet<usize>>,
}

impl TrailingComments {
    pub(super) fn insert(&mut self, source_line: usize, owner_offset: usize, text: String) {
        self.by_owner
            .entry(owner_offset)
            .or_default()
            .push(OwnedTrailingComment { source_line, text });
        self.owners_by_line
            .entry(source_line)
            .or_default()
            .insert(owner_offset);
    }

    pub(super) fn take_line(&mut self, source_line: usize) -> Vec<String> {
        let Some(owner_offsets) = self.owners_by_line.remove(&source_line) else {
            return Vec::new();
        };
        self.take_owner_offsets(owner_offsets)
    }

    pub(super) fn take_range(&mut self, start_offset: usize, end_offset: usize) -> Vec<String> {
        let owner_offsets = self
            .by_owner
            .range(start_offset..end_offset)
            .map(|(owner_offset, _comments)| {
                #[cfg(test)]
                super::super::record_trailing_comment_entries_inspected(_comments.len());
                *owner_offset
            })
            .collect::<Vec<_>>();
        self.take_owner_offsets(owner_offsets)
    }

    pub(super) fn take_owner(&mut self, owner_offset: usize) -> Vec<String> {
        self.take_owner_offsets(std::iter::once(owner_offset))
    }

    fn take_owner_offsets(
        &mut self,
        owner_offsets: impl IntoIterator<Item = usize>,
    ) -> Vec<String> {
        let mut taken = Vec::new();
        for owner_offset in owner_offsets {
            let Some(comments) = self.by_owner.remove(&owner_offset) else {
                continue;
            };
            for comment in comments {
                let remove_line =
                    if let Some(line_owners) = self.owners_by_line.get_mut(&comment.source_line) {
                        line_owners.remove(&owner_offset);
                        line_owners.is_empty()
                    } else {
                        false
                    };
                if remove_line {
                    self.owners_by_line.remove(&comment.source_line);
                }
                taken.push(comment.text);
            }
        }
        taken
    }

    pub(super) fn is_empty(&self) -> bool {
        self.by_owner.is_empty()
    }
}
