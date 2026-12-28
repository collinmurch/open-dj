//! What is shown beside the rows of a mix: times and rounds.

use super::Performance;
use crate::mix::Line;
use gpui::SharedString;

impl Performance {
    /// When a row's moment comes. For the marked row, the time left until then, unless paused.
    pub(crate) fn time_beside(&self, row: usize, is_paused: bool) -> Option<SharedString> {
        let page = self.page.as_ref()?;
        let timeline = page.timeline.as_ref()?;
        let clock = |seconds: f64| {
            let seconds = seconds.max(0.0) as u64;
            format!("{}:{:02}", seconds / 60, seconds % 60)
        };
        if self.row_now() == Some(row) {
            let time = timeline.time(self.marked())?;
            if is_paused || self.is_going() {
                return Some(clock(time).into());
            }
            let last = self.lines[..self.performed].iter().rposition(Line::waits);
            let last = last.map_or(Some(0.0), |last| timeline.time(last))?;
            return Some(format!("-{}", clock(time - last - self.waited)).into());
        }
        let moments = &page.outline.parts.get(row)?.moments;
        let next = moments.iter().find(|line| **line >= self.performed);
        Some(clock(timeline.time(*next.or(moments.last())?)?).into())
    }

    /// Whether a row does nothing, nor anything at its moment.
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
