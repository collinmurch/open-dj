//! The language that mixes are written in, and scripts for `dj` too.

mod moves;
mod shades;
mod words;

pub(crate) use shades::{Shade, shades};
pub(crate) use words::section;
pub use words::without_comment;

use crate::{Control, DeckControl};
use anyhow::{Context as _, bail, ensure};
use engine::{DeckCommand, DeckId, Moment, Pace, Step};
use moves::Move;
use std::{collections::HashMap, slice};
use words::{clock, deck_named, length, quoted, repeats};

/// How far off lengths may be that should add up, such as thirds of a bar.
pub(crate) const NEARLY: f64 = 1e-6;

/// What one line does.
#[derive(Clone, Debug)]
pub enum Act {
    /// Puts the track with this title on a deck.
    Load(DeckId, String),
    Step(Step),
}

impl Act {
    /// The deck whose song it is about.
    pub(crate) fn deck(&self) -> Option<DeckId> {
        match self {
            Self::Load(deck, _) | Self::Step(Step::Deck(deck, _)) => Some(*deck),
            Self::Step(_) => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub act: Act,
    /// What to watch while it happens, and for how long it goes on.
    pub shows: Option<(Control, Pace)>,
    /// Where it is in the text, counted from 0.
    pub row: usize,
    /// It waits for a moment that is written there, not for something held to go back.
    pub(crate) is_moment: bool,
}

impl Line {
    fn new(row: usize, act: Act) -> Self {
        Self {
            act,
            shows: None,
            row,
            is_moment: false,
        }
    }

    fn wait(row: usize, moment: Moment) -> Self {
        Self::new(row, Act::Step(Step::Wait(moment)))
    }

    fn moment(row: usize, moment: Moment) -> Self {
        Self {
            is_moment: true,
            ..Self::wait(row, moment)
        }
    }

    pub(crate) fn waits(&self) -> bool {
        matches!(self.act, Act::Step(Step::Wait(_)))
    }
}

/// Reads the language. What tracks are called is remembered from one text to the next, as a script
/// is read in parts.
#[derive(Debug, Default)]
pub struct Parser {
    /// What each deck's track is called.
    names: [Option<String>; 2],
    /// Where each slider was last put, for those that are held elsewhere to go back to.
    put: HashMap<Control, f32>,
    is_script: bool,
}

/// A line of text that says something.
struct Row<'a> {
    /// Where it is, counted from 0.
    number: usize,
    indent: usize,
    text: &'a str,
}

impl<'a> Row<'a> {
    fn new((number, line): (usize, &'a str)) -> Option<Self> {
        let line = without_comment(line).trim_end();
        let text = line.trim_start();
        (!text.is_empty()).then_some(Self {
            number,
            indent: line.len() - text.len(),
            text,
        })
    }

    fn place(&self) -> String {
        format!("line {}: {}", self.number + 1, self.text)
    }

    fn words(&self) -> Vec<&'a str> {
        self.text.split_whitespace().collect()
    }
}

/// Lines side by side, each with those indented under it.
fn blocks<'r, 'a>(mut rows: &'r [Row<'a>]) -> anyhow::Result<Vec<(&'r Row<'a>, &'r [Row<'a>])>> {
    let mut blocks = Vec::new();
    let indent = rows.first().map_or(0, |row| row.indent);
    while let Some((first, rest)) = rows.split_first() {
        ensure!(
            first.indent == indent,
            "{}: it is not indented like the lines beside it",
            first.place()
        );
        let under = rest.iter().take_while(|row| row.indent > indent);
        let (under, after) = rest.split_at(under.count());
        blocks.push((first, under));
        rows = after;
    }
    Ok(blocks)
}

/// A line, and the move it was written as if it is one.
type Draft = (Line, Option<Move>);

impl Parser {
    pub const LANGUAGE: &str = "\
Lines at the left say when, one after another. What happens then is indented under them.
section \"TITLE\"                 a heading
prepare NAME \"TITLE\" on deck a|b
                                put a track on a deck, and call it NAME from then on; part of a title
                                will do. Nothing is left from the last one: no sync, loop, key or
                                echo, its own tempo, flat, and its fader full. Indented under it is
                                what should be otherwise, without NAME: `low to off`, `sync to NAME`,
                                `bpm to 127`, `loop 2 bars`, or `cue at TIME`, to start from there
at start                        when the mix starts
at NAME TIME                    when that track reaches the beat nearest TIME, such as 2:25
then after LENGTH               that long after the moment before, such as 8 bars, 1/2 beat or 1.5
                                seconds. Nothing waits for what is still moving `over` a while
every LENGTH, N times           from the moment before, go round that often. Indented under it is only:
  on beat N                     that beat of every round, counted from 1; 1.5 is half a beat later
then                            as the last round of an `every` ends

Under a moment there are moves, which all begin together:
NAME.play on|off                start or stop the track
NAME.sync to NAME|off           follow the beats of the track on the other deck
NAME.jump to TIME               go to the beat nearest TIME
NAME.loop LENGTH|off            go round that much again and again
NAME.roll LENGTH for LENGTH     the same for a while, then on from where it would have been without
NAME.key to N semitones [for LENGTH]
                                sound that much higher or lower, such as +5, at the same speed
NAME.SLIDER to VALUE over LENGTH
                                trim, high, mid, low, filter, echo or fader, or the crossfader, which
                                has no NAME; or bpm. VALUE is as the control shows it, such as 80% or
                                -6db; or off, flat for high, mid and low, center for a filter, full
                                for a fader; and a, b or center for the crossfader
NAME.SLIDER snap to VALUE       at once
NAME.SLIDER to VALUE for LENGTH at once, then back to where it was last put";

    /// Reads scripts. What is in them happens when it is reached, among other things, so there a move
    /// needs no moment, nor a moment any moves, and a deck filled by hand is called a or b.
    pub fn for_scripts() -> Self {
        Self {
            is_script: true,
            ..Self::default()
        }
    }

    /// What numbered lines of text do.
    pub fn parse<'a>(
        &mut self,
        text: impl IntoIterator<Item = (usize, &'a str)>,
    ) -> anyhow::Result<Vec<Line>> {
        let rows = text.into_iter().filter_map(Row::new).collect::<Vec<_>>();
        let mut drafts = Vec::new();
        let mut has_started = self.is_script;
        let mut after_rounds = false;
        for (first, under) in blocks(&rows)? {
            let place = || first.place();
            let words = first.words();
            if let ["at" | "then" | "every", ..] = words.as_slice() {
                let is_start = words == ["at", "start"];
                let is_first = drafts.iter().all(|(line, _): &Draft| !line.is_moment);
                ensure!(is_first || !is_start, "{}: a mix only starts once", place());
                ensure!(
                    has_started || is_start,
                    "{}: the first moment of a mix is `at start`",
                    place()
                );
                has_started = true;
            }
            match words.as_slice() {
                ["section", ..] => {
                    let is_titled = section(first.text).is_some() && under.is_empty();
                    ensure!(
                        is_titled,
                        "{}: it is written by itself, such as: section \"Trade the bass\"",
                        place()
                    );
                }
                ["prepare", ..] => drafts.extend(self.prepare(first, under)?),
                ["every", repeated @ ..] => {
                    let (beats, times) = repeats(repeated)
                        .context("it is written such as: every 2 bars, 8 times")
                        .with_context(place)?;
                    ensure!(!under.is_empty(), "{}: {NOTHING}", place());
                    for _ in 0..times {
                        self.round(first, beats, under, &mut drafts)?;
                    }
                    after_rounds = true;
                }
                ["at" | "then", ..] => {
                    let moment = self.moment(&words, after_rounds).with_context(place)?;
                    let is_empty = under.is_empty() && !self.is_script;
                    ensure!(!is_empty, "{}: {NOTHING}", place());
                    drafts.push((Line::moment(first.number, moment), None));
                    self.moves(under, &mut drafts)?;
                    after_rounds = false;
                }
                _ => {
                    ensure!(
                        self.is_script,
                        "{}: a line at the left starts with section, prepare, at, then or every; \
                         a move is indented under the moment it happens",
                        place()
                    );
                    ensure!(under.is_empty(), "{}: nothing goes under a move", place());
                    self.moves(slice::from_ref(first), &mut drafts)?;
                    after_rounds = false;
                }
            }
        }
        self.put_back(drafts)
    }

    fn moment(&self, words: &[&str], after_rounds: bool) -> anyhow::Result<Moment> {
        match words {
            ["at", "start"] => Ok(Moment::Beats(0.0)),
            ["at", name, time] => Ok(Moment::Reaches(self.deck_called(name)?, clock(time)?)),
            ["then", "after", time @ ..] => Ok(match length(time)? {
                Pace::Beats(beats) => Moment::Beats(beats),
                Pace::Seconds(seconds) => Moment::Seconds(seconds),
                Pace::Gentle => bail!("after how long?"),
            }),
            ["then"] => {
                ensure!(
                    after_rounds,
                    "only an `every` has an end to go on from; otherwise say how long after, such \
                     as: then after 2 bars"
                );
                Ok(Moment::Beats(0.0))
            }
            _ => bail!("it is written such as: at start, at future 2:25, or then after 2 bars"),
        }
    }

    /// One round of what is repeated.
    fn round(
        &self,
        every: &Row<'_>,
        beats: f64,
        under: &[Row<'_>],
        drafts: &mut Vec<Draft>,
    ) -> anyhow::Result<()> {
        let mut now = None;
        for (first, under) in blocks(under)? {
            let place = || first.place();
            let words = first.words();
            let ["on", "beat", beat] = words.as_slice() else {
                bail!(
                    "{}: only beats go under `every`, such as: on beat 3",
                    place()
                );
            };
            let beat = beat.parse::<f64>().ok().map(|beat| beat - 1.0);
            let beat = beat.filter(|beat| (0.0..beats - NEARLY).contains(beat));
            let beat = beat.with_context(|| {
                let place = place();
                format!("{place}: a round has {beats} beats, and the first is beat 1")
            })?;
            ensure!(
                now.is_none_or(|now| beat > now),
                "{}: it comes before the beat above it",
                place()
            );
            ensure!(!under.is_empty(), "{}: {NOTHING}", place());
            let wait = Moment::Beats(beat - now.unwrap_or(0.0));
            drafts.push((Line::moment(first.number, wait), None));
            self.moves(under, drafts)?;
            now = Some(beat);
        }
        let rest = Moment::Beats(beats - now.unwrap_or(0.0));
        drafts.push((Line::wait(every.number, rest), None));
        Ok(())
    }

    fn moves(&self, rows: &[Row<'_>], drafts: &mut Vec<Draft>) -> anyhow::Result<()> {
        for (row, under) in blocks(rows)? {
            let place = || row.place();
            ensure!(under.is_empty(), "{}: nothing goes under a move", place());
            drafts.push(draft(
                row,
                self.read_move(&row.words()).with_context(place)?,
            ));
        }
        Ok(())
    }

    fn prepare(&mut self, first: &Row<'_>, under: &[Row<'_>]) -> anyhow::Result<Vec<Draft>> {
        let (deck, title) = self.name(first.text).with_context(|| first.place())?;
        let load = Move {
            act: Act::Load(deck, title),
            pace: Pace::Gentle,
            ..Move::new(deck, DeckControl::Panel, DeckCommand::Sync(false))
        };
        let row = first.number;
        let mut drafts = vec![draft(first, load)];
        // Loading leaves these as they were.
        let sync = Step::Deck(deck, DeckCommand::Sync(false));
        drafts.push((Line::new(row, Act::Step(sync)), None));
        for control in DeckControl::ALL {
            let control = Control::Deck(deck, control);
            if let Some(fraction) = control.resting_fraction()
                && let Some(step) = control.step(fraction, Pace::AT_ONCE)
            {
                self.put.insert(control, fraction);
                drafts.push((Line::new(row, Act::Step(step)), None));
            }
        }
        for (row, under) in blocks(under)? {
            let place = || row.place();
            ensure!(
                under.is_empty(),
                "{}: nothing goes under a setting",
                place()
            );
            let setting = self.setting(deck, &row.words()).with_context(place)?;
            drafts.push(draft(row, setting));
        }
        Ok(drafts)
    }

    /// Reads which deck a track goes on, and its title, and remembers what it is called.
    fn name(&mut self, line: &str) -> anyhow::Result<(DeckId, String)> {
        const EXAMPLE: &str = "it is written such as: prepare future \"Future Avenue\" on deck a";
        let (song, deck) = line.rsplit_once(" on deck ").context(EXAMPLE)?;
        let deck = deck_named(deck.trim()).context("the decks are a and b")?;
        let song = song.trim_start_matches("prepare").trim_start();
        let (name, title) = song.split_once(char::is_whitespace).context(EXAMPLE)?;
        let title = quoted(title).context(EXAMPLE)?;
        let named = |character: char| character.is_alphanumeric() || character == '_';
        ensure!(
            name.chars().all(named) && deck_named(name).is_none(),
            "{name:?} cannot be a name: use letters, digits and _, and not only a or b"
        );
        ensure!(
            self.names[deck.other() as usize].as_deref() != Some(name),
            "the other deck's track is called {name} too"
        );
        self.names[deck as usize] = Some(name.to_owned());
        Ok((deck, title.to_owned()))
    }

    fn deck_called(&self, name: &str) -> anyhow::Result<DeckId> {
        let named = |deck: &DeckId| self.names[*deck as usize].as_deref() == Some(name);
        deck_named(name)
            .filter(|_| self.is_script)
            .or_else(|| DeckId::ALL.into_iter().find(named))
            .with_context(|| format!("no track called {name} is on a deck here"))
    }

    /// Writes out when everything that is held goes back.
    fn put_back(&mut self, drafts: Vec<Draft>) -> anyhow::Result<Vec<Line>> {
        let mut lines = Vec::new();
        // What goes back, and in how many beats. The soonest is first.
        let mut held = Vec::<(f64, Line)>::new();
        for (mut line, written) in drafts {
            match &mut line.act {
                Act::Step(Step::Wait(Moment::Beats(beats))) => {
                    *beats = release(&mut held, *beats, &mut lines);
                }
                // A place in a song may be any number of beats away.
                Act::Step(Step::Wait(Moment::Reaches(..))) => {
                    release(&mut held, f64::INFINITY, &mut lines);
                }
                Act::Step(Step::Wait(Moment::Seconds(_))) => {
                    if let Some((_, back)) = held.first() {
                        bail!(
                            "line {}: say it in bars or beats, as line {} is held for some",
                            line.row + 1,
                            back.row + 1
                        );
                    }
                }
                Act::Load(deck, _) => held.retain(|(_, back)| {
                    !matches!(back.shows, Some((Control::Deck(id, _), _)) if id == *deck)
                }),
                Act::Step(_) => {}
            }
            let row = line.row;
            lines.push(line);
            let Some(written) = written else { continue };
            let control = written.control;
            if let Some(beats) = written.held {
                let step = match (control, written.fraction) {
                    (Control::Deck(deck, _), None) => {
                        Some(Step::Deck(deck, DeckCommand::Roll(None)))
                    }
                    _ => {
                        let put = self.put.get(&control).copied();
                        let before = put.or(control.resting_fraction());
                        before.and_then(|before| control.step(before, Pace::AT_ONCE))
                    }
                };
                let back = Line {
                    shows: Some((control, Pace::AT_ONCE)),
                    ..Line::new(row, Act::Step(step.context("it cannot go back")?))
                };
                let at = held.partition_point(|(other, _)| *other <= beats);
                held.insert(at, (beats, back));
            } else if let Some(fraction) = written.fraction {
                self.put.insert(control, fraction);
            }
        }
        release(&mut held, f64::INFINITY, &mut lines);
        Ok(lines)
    }
}

const NOTHING: &str = "nothing happens then; indent what does under it";

fn draft(row: &Row<'_>, written: Move) -> Draft {
    let pace = written.held.map_or(written.pace, Pace::Beats);
    let line = Line {
        shows: Some((written.control, pace)),
        ..Line::new(row.number, written.act.clone())
    };
    (line, Some(written))
}

/// Lets go of what is held for no longer than `beats`, and returns how many are left after that.
fn release(held: &mut Vec<(f64, Line)>, beats: f64, lines: &mut Vec<Line>) -> f64 {
    let due = held.partition_point(|(left, _)| *left <= beats + NEARLY);
    let mut passed = 0.0;
    for (left, back) in held.drain(..due) {
        lines.push(Line::wait(back.row, Moment::Beats(left - passed)));
        lines.push(back);
        passed = left;
    }
    for (left, _) in held {
        *left -= beats;
    }
    (beats - passed).max(0.0)
}
