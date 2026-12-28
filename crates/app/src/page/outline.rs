//! Which rows are under which, and which of the mix's lines each one is. A repeated row is several.

use crate::mix::Line;
use std::ops::Range;

#[derive(Debug, Default)]
pub(crate) struct Part {
    /// Lines that wait for this row's moment.
    pub(crate) moments: Vec<usize>,
    /// Lines that wait for something to end.
    pub(crate) ends: Vec<usize>,
    /// Lines that do something.
    pub(crate) acts: Vec<usize>,
    /// The rows under it.
    pub(crate) under: Range<usize>,
    /// The last line of it and everything under it. A comment or heading has that of the row it is
    /// about.
    last: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct Outline {
    pub(crate) parts: Vec<Part>,
}

impl Outline {
    /// `indents` are `None` for headings, comments and empty rows.
    pub(crate) fn new(indents: &[Option<usize>], lines: &[Line]) -> Self {
        let rows = indents.iter().enumerate().map(|(row, indent)| {
            let after = &indents[row + 1..];
            let count = indent.map_or(0, |indent| {
                let is_out = |other: &Option<usize>| other.is_some_and(|other| other <= indent);
                after.iter().position(is_out).unwrap_or(after.len())
            });
            Part {
                under: row + 1..row + 1 + count,
                ..Part::default()
            }
        });
        let mut parts = rows.collect::<Vec<_>>();
        for (index, line) in lines.iter().enumerate() {
            let part = &mut parts[line.row];
            match (&line.act, line.is_moment) {
                (_, true) => part.moments.push(index),
                _ if line.waits() => part.ends.push(index),
                _ => part.acts.push(index),
            }
        }
        let own = |part: &Part| {
            let all = [&part.moments, &part.ends, &part.acts];
            all.into_iter()
                .filter_map(|lines| lines.last())
                .max()
                .copied()
        };
        let own = parts.iter().map(own).collect::<Vec<_>>();
        let mut before = None;
        for (row, part) in parts.iter_mut().enumerate() {
            part.last = own[row..part.under.end.max(row + 1)]
                .iter()
                .flatten()
                .max()
                .copied();
            // A row that only names something goes with the one above.
            if indents[row].is_some() {
                before = part.last.or(before);
                part.last = before;
            }
        }
        // Comments and headings are about what is under them.
        let mut after = None;
        for (part, indent) in parts.iter_mut().zip(indents).rev() {
            match indent {
                Some(_) => after = part.last,
                None => part.last = after,
            }
        }
        Self { parts }
    }

    /// Whether a row is over when `line` is the one waited for.
    pub(crate) fn is_done(&self, row: usize, line: usize) -> bool {
        let last = self.parts.get(row).and_then(|part| part.last);
        last.is_none_or(|last| last < line)
    }

    /// The row itself if it does something, or else the rows at its moment, or else all rows under
    /// it.
    pub(crate) fn does(&self, row: usize) -> Vec<usize> {
        let acts = |rows: Range<usize>| {
            let rows = rows.filter(|row| !self.parts[*row].acts.is_empty());
            rows.collect::<Vec<_>>()
        };
        let under = self.parts[row].under.clone();
        let is_head = |row: &usize| !self.parts[*row].moments.is_empty();
        let at_once = acts(under.start..under.clone().find(is_head).unwrap_or(under.end));
        match (self.parts[row].acts.is_empty(), at_once.is_empty()) {
            (false, _) => vec![row],
            (_, false) => at_once,
            _ => acts(under),
        }
    }
}
