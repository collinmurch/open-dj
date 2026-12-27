//! What is said beside the rows of a mix: how long until they happen, and which round it is.

use super::Performance;
use crate::mix::Line;
use gpui::SharedString;

impl Performance {
    /// How long until the moment comes that a row waits for, or the marked row, unless it is over.
    pub(crate) fn time_beside(&self, row: usize) -> Option<SharedString> {
        let page = self.page.as_ref()?;
        let next = match self.row_now() == Some(row) {
            true => self.marked(),
            false => {
                let mut moments = page.outline.parts.get(row)?.moments.iter();
                *moments.find(|line| **line >= self.performed)?
            }
        };
        let timeline = page.timeline.as_ref()?;
        let last = self.lines[..self.performed].iter().rposition(Line::waits);
        let last = last.map_or(Some(0.0), |last| timeline.time(last))?;
        let left = (timeline.time(next)? - last - self.waited).max(0.0) as u64;
        Some(format!("-{}:{:02}", left / 60, left % 60).into())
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
