//! What a package declares. All of it is data, which one parser reads, and from which help, errors
//! and highlighting are made.

use std::ops::RangeInclusive;

/// Words that belong together. Outside the package's own block, they follow its name and a dot.
#[derive(Clone, Debug)]
pub struct Package {
    pub name: &'static str,
    pub forms: Vec<Form>,
    pub things: Vec<Thing>,
}

/// One kind of line.
#[derive(Clone, Debug)]
pub struct Form {
    pub places: &'static [Place],
    /// The line itself, which also identifies the form. Capitals stand for values:
    /// - `LENGTH`: bars or beats
    /// - `DURATION`: bars, beats or seconds
    /// - `TIME`: a place in a track, such as 2:25
    /// - `NUMBER`
    /// - `TEXT`: anything, in quotes
    /// - `DECK`: a or b
    /// - `NAME`: a new name
    /// - `MARK`: one in the line's song
    /// - `SONG.MARK`: one in any song
    /// - `CONTROL`: one of the package's `things`
    /// - `VALUE`: a value of the `CONTROL` before it
    ///
    /// `, ...` after one allows several.
    pub pattern: &'static str,
    pub about: &'static str,
    pub example: &'static str,
    pub moves: Moves,
}

/// What a line leaves changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    /// Nothing to go back to.
    Nothing,
    /// The `CONTROL` it starts with stays at its `VALUE`.
    There,
    /// Ends after its final `LENGTH`, and the package is told. A `CONTROL` that it starts with
    /// returns to where it was last put.
    ThereAndBack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// Not indented.
    Left,
    /// Under `prepare`.
    Setting,
    /// Under a moment.
    Moment,
    /// Under a moment, after a song's name and a dot.
    Song,
    /// In the package's own block, under one of its unindented lines.
    Block,
}

/// Something a line can name, and perhaps read or move.
#[derive(Clone, Debug)]
pub struct Thing {
    pub places: &'static [Place],
    /// `N` stands for a whole number.
    pub name: String,
    pub holds: Holds,
    /// Its value until something sets it.
    pub rest: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub enum Holds {
    /// It can only be pointed at.
    Nothing,
    Amount(&'static Scale),
    /// `on` or `off`.
    Switch,
    /// A length, or `off`.
    Length,
    /// A place in a track.
    Time,
    Text,
}

#[derive(Debug)]
pub struct Scale {
    /// Starts with a space if it is a separate word.
    pub unit: &'static str,
    pub range: RangeInclusive<f64>,
    /// Whether amounts over 0 have a plus.
    pub is_signed: bool,
    /// Decimal places shown.
    pub decimals: usize,
    /// Amounts with names. The name is then the only way to write them.
    pub names: &'static [(&'static str, f64)],
}

impl Scale {
    /// An amount's place in its range, from 0 to 1.
    pub fn fraction(&self, amount: f64) -> f64 {
        let (start, end) = (self.range.start(), self.range.end());
        ((amount - start) / (end - start)).clamp(0.0, 1.0)
    }

    pub fn amount(&self, fraction: f64) -> f64 {
        let (start, end) = (self.range.start(), self.range.end());
        start + fraction * (end - start)
    }

    pub fn write(&self, amount: f64) -> String {
        if let Some((name, _)) = self.names.iter().find(|(_, named)| *named == amount) {
            return (*name).to_owned();
        }
        let plus = if self.is_signed && amount > 0.0 {
            "+"
        } else {
            ""
        };
        let unit = match self.unit.strip_suffix('s') {
            Some(one) if amount.abs() == 1.0 && one.starts_with(' ') => one,
            _ => self.unit,
        };
        format!("{plus}{amount}{unit}")
    }

    /// Describes every amount that can be written.
    pub(crate) fn describe(&self) -> String {
        let names = self.names.iter().map(|(name, _)| format!("{name}, "));
        let bare = |amount: f64| {
            let plain = Self {
                names: &[],
                range: self.range.clone(),
                ..*self
            };
            plain.write(amount)
        };
        let (start, end) = (self.range.start(), self.range.end());
        let names = names.collect::<String>();
        let or = if names.is_empty() { "" } else { "or " };
        format!("{names}{or}{} to {}", bare(*start), bare(*end))
    }
}
