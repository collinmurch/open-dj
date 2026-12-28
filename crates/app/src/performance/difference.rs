//! Compares two versions of a mix, and finds where each line has moved.

use crate::mix::Line;

/// The most lines added and removed in one place. Beyond that, all later lines count as changed.
const FARTHEST: usize = 256;
/// How many lines in a row must match, since mixes often repeat single lines.
const ALIKE: usize = 2;

#[derive(Debug)]
pub(super) struct Difference {
    /// The first line that does something else. `None` if only the text differs.
    pub(super) first: Option<usize>,
    /// For each old line, its new index. A removed line has the index of what replaced it.
    now: Vec<usize>,
    count: usize,
}

impl Difference {
    pub(super) fn between(before: &[Line], after: &[Line]) -> Self {
        let mut first = None;
        let mut now = Vec::with_capacity(before.len());
        let mut next = 0;
        loop {
            let (old, new) = (&before[now.len()..], &after[next..]);
            let same = old.iter().zip(new);
            let same = same.take_while(|(one, other)| one.does_as(other)).count();
            now.extend(next..next + same);
            next += same;
            let (old, new) = (&old[same..], &new[same..]);
            if old.is_empty() && new.is_empty() {
                break;
            }
            first.get_or_insert(now.len());
            let (gone, come) = next_alike(old, new);
            // Added lines stand in for removed ones.
            now.extend((0..gone).map(|line| next + line.min(come)));
            next += come;
        }
        Self {
            first,
            now,
            count: after.len(),
        }
    }

    /// The new index of an old line.
    pub(super) fn follow(&self, line: usize) -> usize {
        self.now.get(line).map_or(self.count, |now| *now)
    }

    /// The old index of a new line, or of the next line that is old.
    pub(super) fn before(&self, line: usize) -> usize {
        self.now.partition_point(|now| *now < line)
    }
}

/// How many lines were removed and added before both versions match again.
fn next_alike(before: &[Line], after: &[Line]) -> (usize, usize) {
    let is_alike = |gone: usize, come: usize| {
        let (Some(before), Some(after)) = (before.get(gone..), after.get(come..)) else {
            return false;
        };
        let mut pairs = before.iter().zip(after).take(ALIKE);
        let ends_alike = before.len().min(ALIKE) == after.len().min(ALIKE);
        !before.is_empty() && ends_alike && pairs.all(|(one, other)| one.does_as(other))
    };
    let ways = (1..=FARTHEST).flat_map(|both| (0..=both).map(move |gone| (gone, both - gone)));
    let mut ways = ways.filter(|(gone, come)| is_alike(*gone, *come));
    ways.next().unwrap_or((before.len(), after.len()))
}
