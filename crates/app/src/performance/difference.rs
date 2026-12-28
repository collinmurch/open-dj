//! Which lines of a mix do something else than before, and where the others are now.

use crate::mix::Line;

/// How many lines may have been put in or taken out at once. With more, all after them count as other lines.
const FARTHEST: usize = 256;
/// So many lines have to be the same for them to be the ones that were there, as a mix often repeats one.
const ALIKE: usize = 2;

#[derive(Debug)]
pub(super) struct Difference {
    /// The first line that is not as it was. Without one there is no difference but in what is to be read.
    pub(super) first: Option<usize>,
    /// For each line there was, where it is now, or else what is there instead.
    now: Vec<usize>,
    /// How many lines there are now.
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
            // Those that come instead stand in for those that are gone.
            now.extend((0..gone).map(|line| next + line.min(come)));
            next += come;
        }
        Self {
            first,
            now,
            count: after.len(),
        }
    }

    /// Where a line is now.
    pub(super) fn follow(&self, line: usize) -> usize {
        self.now.get(line).map_or(self.count, |now| *now)
    }

    /// Which line was where this one is now, or the next that there was.
    pub(super) fn before(&self, line: usize) -> usize {
        self.now.partition_point(|now| *now < line)
    }
}

/// How many lines are gone, and how many have come, until both go on alike.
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
