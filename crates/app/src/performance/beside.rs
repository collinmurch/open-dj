//! What is said beside the rows of a mix: when they happen, and which round it is.

use super::Performance;
use engine::Snapshot;
use gpui::SharedString;

const BEATS_IN_A_BAR: u64 = 4;

/// So many bars, and beats beside them, as in `1.2`.
fn bars(beats: u64) -> String {
    format!("{}.{}", beats / BEATS_IN_A_BAR, beats % BEATS_IN_A_BAR)
}

/// A beat counts until it is over, and however late it is, there are no fewer than none.
fn left(beats: f64) -> SharedString {
    const NEARLY: f64 = 1e-3;
    format!("-{}", bars((beats - NEARLY).ceil().max(0.0) as u64)).into()
}

impl Performance {
    /// Beside a row that waits for a moment, when that comes: in bars and beats from now if it is counted
    /// from a place that has been, or is the next to come, and else on the clock. Beside that place, how
    /// long ago it was.
    pub(crate) fn time_beside(&self, row: usize, now: &Snapshot) -> Option<SharedString> {
        let page = self.page.as_ref()?;
        let part = page.outline.parts.get(row)?;
        let is_now = self.row_now() == Some(row);
        if self.is_ready && !self.is_going() {
            let since = page.outline.since_place(self.performed);
            // One that was asked for need not be a moment.
            let next = match is_now {
                true => Some(self.marked()),
                false => part
                    .moments
                    .iter()
                    .copied()
                    .find(|line| *line >= self.performed),
            };
            match (next, since) {
                (Some(next), Some(since)) if since.contains(&next) => {
                    return Some(left(self.lines[next].beats - self.beats(now)));
                }
                (Some(_), since) if is_now => {
                    return Some(left(self.remaining(since.map(|since| since.start), now)?));
                }
                (None, Some(since)) if part.moments == [since.start] => {
                    return Some(bars(self.beats(now) as u64).into());
                }
                _ => {}
            }
        }
        let mut moments = part.moments.iter();
        let next = moments.find(|line| **line >= self.performed);
        let time = page.timeline.as_ref()?;
        let time = time.time(*next.or(part.moments.last())?)?.max(0.0) as u64;
        Some(format!("{}:{:02}", time / 60, time % 60).into())
    }

    /// How many beats ago the last place in a song was, or the start.
    fn beats(&self, now: &Snapshot) -> f64 {
        let last = self.lines[..self.performed]
            .iter()
            .rfind(|line| line.waits());
        last.map_or(0.0, |line| line.beats) + now.waited
    }

    /// How many beats until the line to look out for, which is after the next place in a song or is that,
    /// from the last place, which was where `since` starts.
    fn remaining(&self, since: Option<usize>, now: &Snapshot) -> Option<f64> {
        let page = self.page.as_ref()?;
        let timeline = page.timeline.as_ref()?;
        // The mix itself starts with none before it.
        let last = since.and_then(|line| timeline.beats_until(line));
        let marked = self.marked();
        let next = page.outline.since_place(marked + 1)?.start;
        let next = timeline.beats_until(next)? + self.lines[marked].beats;
        Some(next - last.unwrap_or(0.0) - self.beats(now))
    }

    /// Whether nothing comes of a row, or for one that says when, of anything that happens then.
    pub(crate) fn is_row_cancelled(&self, row: usize) -> bool {
        let Some(page) = &self.page else {
            return false;
        };
        let rows = page.outline.does(row);
        let is_cancelled = |row: &usize| {
            let acts = &page.outline.parts[*row].acts;
            let next = acts.iter().find(|line| **line >= self.performed);
            next.or(acts.last())
                .is_some_and(|line| self.is_cancelled(*line))
        };
        !rows.is_empty() && rows.iter().all(is_cancelled)
    }

    /// Which round it is, beside a row whose rounds are going by.
    pub(crate) fn round_beside(&self, row: usize) -> Option<SharedString> {
        let part = self.page.as_ref()?.outline.parts.get(row)?;
        let (rounds, now) = (&part.moments, self.marked());
        let end = part.ends.last().filter(|_| part.acts.is_empty())?;
        let round = rounds.partition_point(|start| *start < now).max(1);
        (*rounds.first()?..=*end)
            .contains(&now)
            .then(|| format!("{round} of {}", rounds.len()).into())
    }
}
