//! The text of a mix: its rows, and which of the mix's lines each one is.

mod guides;
mod outline;

use crate::{Mix, motion::Motion, scroll::Scroll, theme};
use engine::{DeckId, Timeline};
use gpui::{HighlightStyle, Pixels, SharedString, Task, px};
use guides::guides;
use language::Shade;
use outline::Outline;
use std::{ops::Range, sync::Arc};

pub(crate) const ROW: Pixels = px(22.0);

pub(crate) enum Kind {
    Title,
    Note,
    Code,
}

pub(crate) struct Row {
    pub(crate) text: SharedString,
    pub(crate) highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// Without its indent or comment.
    pub(crate) code: Range<usize>,
    /// Its indent in characters, or `None` if empty.
    pub(crate) column: Option<usize>,
    /// Columns of the blocks that it is in.
    pub(crate) guides: Vec<usize>,
    pub(crate) kind: Kind,
}

impl Row {
    fn new(line: &str, shades: &[(Range<usize>, Shade)]) -> Self {
        let find = |wanted| shades.iter().find(|(_, shade)| *shade == wanted);
        let note = find(Shade::Note).map(|(range, _)| range.start);
        let code = line[..note.unwrap_or(line.len())].trim_end();
        let code = code.len() - code.trim_start().len()..code.len();
        let (text, kind) = if let Some((title, _)) = find(Shade::Title) {
            (line[title.clone()].trim_matches('"'), Kind::Title)
        } else if let Some(note) = note.filter(|_| code.is_empty()) {
            let note = line[note..].trim_start_matches('#');
            (note.trim_start(), Kind::Note)
        } else {
            (line, Kind::Code)
        };
        let color = |shade| match shade {
            Shade::Song(deck) => theme::accent(DeckId::ALL[deck]),
            Shade::Word | Shade::Title | Shade::Note => theme::muted(),
        };
        let shades = shades.iter().filter(|_| matches!(kind, Kind::Code));
        let shades = shades.map(|(range, shade)| (range.clone(), color(*shade).into()));
        let mut highlights = shades.collect::<Vec<(Range<usize>, HighlightStyle)>>();
        // Drawn from the left.
        highlights.sort_by_key(|(range, _)| range.start);
        Self {
            text: text.to_owned().into(),
            highlights,
            code,
            column: line.find(|letter| letter != ' '),
            guides: Vec::new(),
            kind,
        }
    }

    /// `None` for headings, comments and empty rows.
    fn indent(&self) -> Option<usize> {
        let is_code = matches!(self.kind, Kind::Code) && !self.code.is_empty();
        is_code.then_some(self.code.start)
    }
}

/// A mix as written, and when everything in it happens.
pub(crate) struct Page {
    pub(crate) name: SharedString,
    pub(crate) rows: Vec<Row>,
    pub(crate) outline: Outline,
    /// When each line is performed, once known.
    pub(crate) timeline: Option<Arc<Timeline>>,
    /// The last timeline and how many steps still agree with it.
    pub(crate) previous: Option<(Arc<Timeline>, usize)>,
    /// Works out `timeline`.
    pub(crate) timing: Option<Task<()>>,
    pub(crate) scroll: Scroll,
    pub(crate) row_drawn: Option<usize>,
    /// Since it was last drawn.
    pub(crate) is_scrolled_by_hand: bool,
    /// The user is looking at another part, so the text stays where it is.
    pub(crate) is_elsewhere: bool,
}

impl Page {
    pub(crate) fn new(name: SharedString, mix: &Mix) -> Self {
        let rows = mix.text.iter().zip(&mix.shades);
        let rows = rows.map(|(line, shades)| Row::new(line, shades));
        let mut rows = rows.collect::<Vec<_>>();
        let indents = rows.iter().map(Row::indent).collect::<Vec<_>>();
        let outline = Outline::new(&indents, &mix.lines);
        let columns = rows.iter().map(|row| row.column).collect::<Vec<_>>();
        let under = outline.parts.iter().map(|part| &part.under);
        for (row, guides) in rows.iter_mut().zip(guides(&columns, under)) {
            row.guides = guides;
        }
        Self {
            name,
            outline,
            rows,
            timeline: None,
            previous: None,
            timing: None,
            scroll: Scroll::new(ROW),
            row_drawn: None,
            is_scrolled_by_hand: false,
            is_elsewhere: false,
        }
    }

    /// Replaces the text with that of `other`, but stays scrolled where it is. Keep the timing of unchanged lines.
    pub(crate) fn revise(&mut self, other: Self, first: Option<usize>) {
        (self.rows, self.outline) = (other.rows, other.outline);
        if let Some(first) = first {
            self.previous = self.timeline.take().map(|timeline| (timeline, first));
            self.timing = None;
        }
    }

    /// Keeps the current row in sight, unless the user is looking elsewhere. Call before drawing.
    /// Returns whether the text has moved.
    pub(crate) fn follow(&mut self, row: Option<usize>, height: f32, motion: &Motion) -> bool {
        let has_moved = self.scroll.advance(self.rows.len(), height, motion);
        let Some(row) = row else { return has_moved };
        let is_in_sight = self.scroll.shows(row);
        if std::mem::take(&mut self.is_scrolled_by_hand) {
            self.is_elsewhere = !is_in_sight;
        }
        let has_changed = self.row_drawn.replace(row) != Some(row);
        let is_lost = !is_in_sight && !self.scroll.is_gliding();
        if !self.is_elsewhere && (has_changed || is_lost) {
            self.scroll.center(row, motion);
        }
        has_moved
    }
}
