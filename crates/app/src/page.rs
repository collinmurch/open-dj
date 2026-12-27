//! A mix as it was written: its rows, and which lines each of them is.

use crate::{
    language::{Act, Line, Shade, section, shades, without_comment},
    motion::Motion,
    scroll::Scroll,
    theme,
};
use engine::Timeline;
use gpui::{HighlightStyle, Pixels, SharedString, Task, px};
use std::{collections::HashMap, ops::Range, sync::Arc};

pub(crate) const ROW: Pixels = px(22.0);

pub(crate) enum Kind {
    Title,
    Note,
    Code,
}

pub(crate) struct Row {
    pub(crate) text: SharedString,
    pub(crate) highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// All but its indent, and what is noted after it.
    pub(crate) code: Range<usize>,
    pub(crate) kind: Kind,
}

impl Row {
    fn new(line: &str, shades: Vec<(Range<usize>, Shade)>) -> Self {
        let (text, kind) = if let Some(title) = section(without_comment(line)) {
            (title, Kind::Title)
        } else if let Some(note) = line.trim_start().strip_prefix('#') {
            (note.trim_start(), Kind::Note)
        } else {
            (line, Kind::Code)
        };
        let color = |shade| match shade {
            Shade::Word | Shade::Note => theme::muted(),
            Shade::Track(deck) => theme::accent(deck),
        };
        let shades = shades
            .into_iter()
            .filter(|_| matches!(kind, Kind::Code))
            .map(|(range, shade)| (range, color(shade).into()));
        let code = without_comment(line).trim_end();
        Self {
            text: text.to_owned().into(),
            highlights: shades.collect(),
            code: code.len() - code.trim_start().len()..code.len(),
            kind,
        }
    }
}

/// What an `every` goes round.
pub(crate) struct Rounds {
    /// Its first line.
    pub(crate) start: usize,
    /// The last line of each round.
    pub(crate) ends: Vec<usize>,
}

/// A mix as it was written, and when everything in it happens.
pub(crate) struct Page {
    pub(crate) name: SharedString,
    pub(crate) rows: Vec<Row>,
    /// For each row that waits for a moment, which lines do, as it may be repeated.
    pub(crate) moments: HashMap<usize, Vec<usize>>,
    /// For each row that repeats what is under it.
    pub(crate) rounds: HashMap<usize, Rounds>,
    /// For each row that does something, the lines that do it, each time that it is repeated. For one that
    /// says when, they are those of what is under it.
    pub(crate) does: HashMap<usize, Vec<Range<usize>>>,
    /// For each line, how many rows are over and done with when it is the one waited for.
    pub(crate) done: Vec<usize>,
    /// When each line is performed, once that is known.
    pub(crate) timeline: Option<Arc<Timeline>>,
    /// Finds `timeline`.
    pub(crate) timing: Option<Task<()>>,
    pub(crate) scroll: Scroll,
    /// The row that was happening when last drawn.
    pub(crate) row_drawn: Option<usize>,
    /// Since it was last drawn.
    pub(crate) is_scrolled_by_hand: bool,
    /// Someone is looking at another part, so the text stays where it is.
    pub(crate) is_elsewhere: bool,
}

impl Page {
    pub(crate) fn new(name: SharedString, text: &[String], lines: &[Line]) -> Self {
        let rows = text.iter().zip(shades(text));
        let rows = rows.map(|(line, shades)| Row::new(line, shades));
        let rows = rows.collect::<Vec<_>>();
        let mut moments = HashMap::<_, Vec<_>>::new();
        let mut rounds = HashMap::new();
        let mut does = HashMap::<_, Vec<_>>::new();
        for (index, line) in lines.iter().enumerate() {
            let done = if line.is_moment {
                let is_under = |line: &&Line| !line.waits() && !matches!(line.act, Act::Load(..));
                let under = lines[index + 1..].iter().take_while(is_under).count();
                index + 1..index + 1 + under
            } else {
                index..index + usize::from(!line.waits())
            };
            if !done.is_empty() {
                does.entry(line.row).or_default().push(done);
            }
            if line.is_moment {
                moments.entry(line.row).or_default().push(index);
            } else if text[line.row].starts_with("every") {
                let start = || lines.iter().position(|under| under.row > line.row);
                let rounds = rounds.entry(line.row).or_insert_with(|| Rounds {
                    start: start().unwrap_or(index),
                    ends: Vec::new(),
                });
                let start = rounds.ends.last().map_or(rounds.start, |end| end + 1);
                does.entry(line.row).or_default().push(start..index);
                rounds.ends.push(index);
            }
        }
        let mut first = rows.len();
        let done = lines.iter().rev().map(|line| {
            first = first.min(line.row);
            // The notes and titles over a moment are about it.
            let is_over = |row: &&Row| !matches!(row.kind, Kind::Code) || row.text.is_empty();
            first - rows[..first].iter().rev().take_while(is_over).count()
        });
        let mut done = done.collect::<Vec<_>>();
        done.reverse();
        Self {
            name,
            rows,
            moments,
            rounds,
            does,
            done,
            timeline: None,
            timing: None,
            scroll: Scroll::new(ROW),
            row_drawn: None,
            is_scrolled_by_hand: false,
            is_elsewhere: false,
        }
    }

    /// Keeps the row that is happening in sight, unless someone is looking at another. To be called
    /// before drawing. Returns whether the text has moved.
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
