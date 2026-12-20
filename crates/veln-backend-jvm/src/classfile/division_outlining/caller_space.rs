use std::cmp::Reverse;
use std::ops::Range;

#[derive(Default)]
pub(in crate::classfile) struct CallerSpace {
    regions: Vec<Region>,
    branches: Vec<(Range<usize>, usize)>,
}

struct Region {
    code: Range<usize>,
    saved: usize,
}

impl CallerSpace {
    pub(super) fn record_region(&mut self, code: Range<usize>, replacement: usize) {
        let saved = code.len().saturating_sub(replacement);
        self.regions.push(Region { code, saved });
    }

    pub(in crate::classfile) fn record_branch(&mut self, pos: usize, target: usize) {
        let max = if pos < target { 32_767 } else { 32_768 };
        let code = pos.min(target)..pos.max(target);
        let excess = code.len() - max;
        self.branches.push((code, excess));
    }

    pub(in crate::classfile) fn select(mut self, code_len: usize) -> Option<Vec<bool>> {
        let mut selected = vec![false; self.regions.len()];
        let mut savings = Savings::new(&self.regions);
        // First make space where a short branch actually needs it. Straight-line
        // regions have no branches into or out of their interior, so a cut
        // shrinks precisely the intervals containing it.
        self.branches.sort_unstable_by_key(|(code, _)| code.end);
        for (code, excess) in self.branches {
            let lo = self
                .regions
                .partition_point(|region| region.code.start < code.start);
            let hi = self
                .regions
                .partition_point(|region| region.code.end <= code.end);
            savings.reclaim(lo..hi, excess, &mut selected)?;
        }
        savings.reclaim(
            0..self.regions.len(),
            code_len.saturating_sub(usize::from(u16::MAX)),
            &mut selected,
        )?;
        Some(selected)
    }
}

// A range query counts cuts already shared with other branches and finds the
// next best cut. Planning visits O(log n) nodes per branch and per selected
// candidate; it never re-emits the method to compare individual candidates.
#[derive(Clone, Copy, Default)]
struct Room {
    saved: usize,
    best: (usize, Reverse<usize>),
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
    fn new(regions: &[Region]) -> Self {
        let leaves = regions.len().next_power_of_two();
        let mut rooms = vec![Room::default(); leaves * 2];
        for (index, region) in regions.iter().enumerate() {
            rooms[leaves + index].best = (region.saved, Reverse(index));
        }
        for node in (1..leaves).rev() {
            rooms[node] = rooms[node * 2].merge(rooms[node * 2 + 1]);
        }
        Self { leaves, rooms }
    }

    fn reclaim(&mut self, range: Range<usize>, excess: usize, selected: &mut [bool]) -> Option<()> {
        let mut room = self.query(range.clone());
        while room.saved < excess {
            let (bytes, Reverse(index)) = room.best;
            if bytes == 0 {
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
        assert_eq!(space.select(65_558), Some(vec![true, false, true, true]),);
    }
}
