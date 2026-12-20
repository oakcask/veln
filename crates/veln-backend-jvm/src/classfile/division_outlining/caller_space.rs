use std::cmp::Reverse;
use std::ops::Range;

#[derive(Default)]
pub(in crate::classfile) struct CallerSpace {
    replacements: Vec<Replacement>,
    regions: usize,
    branches: Vec<(Range<usize>, usize)>,
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::classfile) struct CallerLayout {
    pub(super) regions: Vec<bool>,
    pub(super) helpers: Vec<bool>,
}

struct Replacement {
    code: Range<usize>,
    saved: usize,
    kind: ReplacementKind,
}

#[derive(Clone, Copy)]
enum ReplacementKind {
    Region(usize),
    Helper(usize),
}

impl CallerSpace {
    pub(super) fn record_region(&mut self, code: Range<usize>, replacement: usize) {
        let kind = ReplacementKind::Region(self.regions);
        self.regions += 1;
        self.record_replacement(code, replacement, kind);
    }

    pub(in crate::classfile) fn record_site(&mut self, code: Range<usize>, site: usize) {
        self.record_replacement(code, 3, ReplacementKind::Helper(site));
    }

    fn record_replacement(&mut self, code: Range<usize>, width: usize, kind: ReplacementKind) {
        let saved = code.len().saturating_sub(width);
        if saved > 0 {
            self.replacements.push(Replacement { code, saved, kind });
        }
    }

    pub(in crate::classfile) fn record_branch(&mut self, pos: usize, target: usize) {
        let max = if pos < target { 32_767 } else { 32_768 };
        let code = pos.min(target)..pos.max(target);
        let excess = code.len() - max;
        self.branches.push((code, excess));
    }

    pub(in crate::classfile) fn select(
        mut self,
        code_len: usize,
        sites: usize,
    ) -> Option<CallerLayout> {
        if self.regions == 0 {
            return None;
        }
        let mut selected = vec![false; self.replacements.len()];
        let mut savings = Savings::new(&self.replacements);
        // First make space where a short branch actually needs it. A branch
        // can only benefit from cuts and narrower calls inside its interval.
        self.branches.sort_unstable_by_key(|(code, _)| code.end);
        for (code, excess) in self.branches {
            let lo = self
                .replacements
                .partition_point(|replacement| replacement.code.start < code.start);
            let hi = self
                .replacements
                .partition_point(|replacement| replacement.code.end <= code.end);
            savings.reclaim(lo..hi, excess, &mut selected, true)?;
        }
        // Spend pool entries on short calls only for constrained branches.
        // For the total method size, count their savings but prefer to move
        // code instead of introducing more helpers.
        savings.reclaim(
            0..self.replacements.len(),
            code_len.saturating_sub(usize::from(u16::MAX)),
            &mut selected,
            false,
        )?;
        let mut layout = CallerLayout {
            regions: vec![false; self.regions],
            helpers: vec![false; sites],
        };
        for (replacement, selected) in self.replacements.into_iter().zip(selected) {
            if selected {
                match replacement.kind {
                    ReplacementKind::Region(index) => layout.regions[index] = true,
                    ReplacementKind::Helper(site) => layout.helpers[site] = true,
                }
            }
        }
        // Without a cut, leave helper-only layouts to the normal retry and
        // class partitioning path.
        layout.regions.contains(&true).then_some(layout)
    }
}

// A range query counts savings already shared with other branches and finds
// the next replacement. Cuts take priority over per-site pool costs. Planning
// visits O(log n) nodes per branch and selected replacement, without re-emission.
#[derive(Clone, Copy, Default)]
struct Room {
    saved: usize,
    best: (bool, usize, Reverse<usize>),
}

impl Room {
    fn merge(self, other: Self) -> Self {
        Self {
            saved: self.saved + other.saved,
            best: self.best.max(other.best),
        }
    }
}

struct Savings {
    leaves: usize,
    rooms: Vec<Room>,
}

impl Savings {
    fn new(replacements: &[Replacement]) -> Self {
        let leaves = replacements.len().next_power_of_two();
        let mut rooms = vec![Room::default(); leaves * 2];
        for (index, replacement) in replacements.iter().enumerate() {
            rooms[leaves + index].best = (
                matches!(replacement.kind, ReplacementKind::Region(_)),
                replacement.saved,
                Reverse(index),
            );
        }
        for node in (1..leaves).rev() {
            rooms[node] = rooms[node * 2].merge(rooms[node * 2 + 1]);
        }
        Self { leaves, rooms }
    }

    fn reclaim(
        &mut self,
        range: Range<usize>,
        excess: usize,
        selected: &mut [bool],
        allow_helpers: bool,
    ) -> Option<()> {
        let mut room = self.query(range.clone());
        while room.saved < excess {
            let (is_region, bytes, Reverse(index)) = room.best;
            if bytes == 0 || (!is_region && !allow_helpers) {
                return None;
            }
            selected[index] = true;
            let mut node = self.leaves + index;
            self.rooms[node] = Room {
                saved: bytes,
                ..Room::default()
            };
            while node > 1 {
                node /= 2;
                self.rooms[node] = self.rooms[node * 2].merge(self.rooms[node * 2 + 1]);
            }
            room = self.query(range.clone());
        }
        Some(())
    }

    fn query(&self, range: Range<usize>) -> Room {
        let (mut lo, mut hi) = (self.leaves + range.start, self.leaves + range.end);
        let mut room = Room::default();
        while lo < hi {
            if lo % 2 == 1 {
                room = room.merge(self.rooms[lo]);
                lo += 1;
            }
            if hi % 2 == 1 {
                hi -= 1;
                room = room.merge(self.rooms[hi]);
            }
            lo /= 2;
            hi /= 2;
        }
        room
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_cuts_reclaim_code_inside_each_constrained_interval() {
        let mut space = CallerSpace::default();
        for code in [0..20, 100..112, 32_762..32_775, 64_000..64_011] {
            space.record_region(code, 3);
        }
        space.record_branch(60, 32_835); // Needs 8 bytes from this interval.
        space.record_branch(65_540, 32_758); // Needs 14, including the shared cut.
        // The largest cut is outside both branches, but is also needed to
        // reclaim 23 bytes overall. The small cut in the first branch isn't.
        assert_eq!(
            space.select(65_558, 0),
            Some(CallerLayout {
                regions: vec![true, false, true, true],
                helpers: vec![],
            }),
        );
    }
}
