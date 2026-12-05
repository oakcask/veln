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

    pub(super) fn take_line_in_range(
        &mut self,
        source_line: usize,
        start_offset: usize,
        end_offset: usize,
    ) -> Vec<String> {
        if start_offset >= end_offset {
            return Vec::new();
        }
        let Some(owners) = self.owners_by_line.get(&source_line) else {
            return Vec::new();
        };
        let owners = owners
            .range(start_offset..end_offset)
            .copied()
            .collect::<Vec<_>>();
        self.take_owner_offsets(owners)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_line_takes_preserve_other_owners_and_both_indexes() {
        let mut comments = TrailingComments::default();
        comments.insert(2, 10, "# before subject".into());
        comments.insert(2, 20, "# subject".into());
        comments.insert(2, 30, "# sibling".into());
        comments.insert(3, 25, "# other line".into());

        for (start, end) in [(20, 20), (30, 20), (usize::MAX, 0)] {
            assert!(comments.take_line_in_range(2, start, end).is_empty());
        }
        assert!(comments.take_line_in_range(1, 20, 30).is_empty());
        assert_eq!(comments.take_line_in_range(2, 20, 30), ["# subject"]);
        assert!(comments.take_owner(20).is_empty());
        assert_eq!(comments.take_line(2), ["# before subject", "# sibling"]);
        assert_eq!(comments.take_range(20, 30), ["# other line"]);
        assert!(comments.is_empty());
        assert!(comments.owners_by_line.is_empty());
    }
}
