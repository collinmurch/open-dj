//! Which rows are under which, and which of a mix's lines each of them is. What is repeated is several.

use crate::mix::Line;
use engine::{Moment, Step};
use std::ops::Range;

#[derive(Debug, Default)]
pub(crate) struct Part {
    /// Those of its lines that wait for the moment that it says.
    pub(crate) moments: Vec<usize>,
    /// Those that wait for the end of something.
    pub(crate) ends: Vec<usize>,
    /// Those that do something.
    pub(crate) acts: Vec<usize>,
    /// The rows that are under it.
    pub(crate) under: Range<usize>,
    /// The last line of it and all that is under it. For a row that is only to be read, it is that of the
    /// row that it is about.
    last: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct Outline {
    pub(crate) parts: Vec<Part>,
    /// The lines that wait for the start, or for a place in a song.
    places: Vec<usize>,
}

impl Outline {
    /// `indents` are those of the rows, or `None` for those that are only to be read.
    pub(crate) fn new(indents: &[Option<usize>], lines: &[Line]) -> Self {
        let rows = indents.iter().enumerate().map(|(row, indent)| {
            let is_out = |other: &Option<usize>| other.is_some_and(|other| Some(other) <= *indent);
            let after = &indents[row + 1..];
            let count = after.iter().position(is_out).unwrap_or(after.len());
            let count = if indent.is_some() { count } else { 0 };
            Part {
                under: row + 1..row + 1 + count,
                ..Part::default()
            }
        });
        let mut parts = rows.collect::<Vec<_>>();
        let mut places = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let part = &mut parts[line.row];
            match (&line.act, line.is_moment) {
                (_, true) => part.moments.push(index),
                _ if line.waits() => part.ends.push(index),
                _ => part.acts.push(index),
            }
            let is_place = matches!(
                line.act,
                crate::mix::Act::Step(Step::Wait(Moment::Reaches(..)))
            );
            if is_place || line.is_moment && places.is_empty() {
                places.push(index);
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
            // One that only says what something is called goes with what is over it.
            if indents[row].is_some() {
                before = part.last.or(before);
                part.last = before;
            }
        }
        // Notes and titles are about what is under them.
        let mut after = None;
        for (part, indent) in parts.iter_mut().zip(indents).rev() {
            match indent {
                Some(_) => after = part.last,
                None => part.last = after,
            }
        }
        Self { parts, places }
    }

    /// Whether all of a row is over when `line` is the one waited for.
    pub(crate) fn is_done(&self, row: usize, line: usize) -> bool {
        let last = self.parts.get(row).and_then(|part| part.last);
        last.is_none_or(|last| last < line)
    }

    /// The lines from the last place that has been waited for, once so many lines have been performed, to
    /// the next.
    pub(crate) fn since_place(&self, performed: usize) -> Option<Range<usize>> {
        let next = self.places.partition_point(|place| *place < performed);
        let start = *self.places.get(next.checked_sub(1)?)?;
        Some(start..self.places.get(next).copied().unwrap_or(usize::MAX))
    }

    /// The rows that do something at the moment that this one says, or else whenever it does.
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
