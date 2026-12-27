//! What a package declares. It has no parser of its own: all of this is data, which the one there is
//! reads, and which help, errors and highlighting are made from.

use std::ops::RangeInclusive;

/// Words that belong together. Outside its own block, they are written after its name and a dot.
#[derive(Clone, Debug)]
pub struct Package {
    pub name: &'static str,
    pub forms: Vec<Form>,
    pub things: Vec<Thing>,
}

/// One way to say one thing.
#[derive(Clone, Debug)]
pub struct Form {
    /// Where it can be written.
    pub places: &'static [Place],
    /// The line itself. What is in capitals stands for something:
    /// - `LENGTH`: some bars or beats
    /// - `DURATION`: the same, or seconds
    /// - `TIME`: a place in a track, such as 2:25
    /// - `NUMBER`
    /// - `TEXT`: anything, in quotes
    /// - `DECK`: a or b
    /// - `NAME`: a new name
    /// - `MARK`: one in the song that the line is about
    /// - `SONG.MARK`: one in any song
    /// - `CONTROL`: the name of one of the package's `things`
    /// - `VALUE`: what the `CONTROL` before it holds
    ///
    /// With `, ...` after it, there may be several.
    ///
    /// Whoever declared it knows it again by this.
    pub pattern: &'static str,
    pub about: &'static str,
    /// Something it could say.
    pub example: &'static str,
    pub moves: Moves,
}

/// What a line leaves behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    /// Nothing that anything goes back to.
    Nothing,
    /// The `CONTROL` that it starts with is at its `VALUE` from then on.
    There,
    /// It is over after the `LENGTH` that it ends with, and whoever declared it is told. If it starts with
    /// a `CONTROL`, that goes back to where it was last put.
    ThereAndBack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// At the left.
    Left,
    /// Under `prepare`.
    Setting,
    /// Under a moment.
    Moment,
    /// Under a moment, after a song's name and a dot.
    Song,
    /// In the package's own block, which is under a line that it has at the left.
    Block,
}

/// Something that can be named in a line, and perhaps read or moved.
#[derive(Clone, Debug)]
pub struct Thing {
    /// Where it can be written.
    pub places: &'static [Place],
    /// `N` stands for a whole number.
    pub name: String,
    pub holds: Holds,
    /// Where it is unless something else is said.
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

/// How an amount is written.
#[derive(Debug)]
pub struct Scale {
    /// With a space before it if it is a word of its own.
    pub unit: &'static str,
    pub range: RangeInclusive<f64>,
    /// Whether what is over 0 has a plus.
    pub is_signed: bool,
    /// How many digits of it there are to see, after the dot.
    pub decimals: usize,
    /// Amounts that have a name, which is then the only way to write them.
    pub names: &'static [(&'static str, f64)],
}

impl Scale {
    /// How far along its range an amount is, from 0 to 1.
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

    /// All that can be written.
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
