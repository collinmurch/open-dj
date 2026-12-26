//! The language that mixes are written in, and scripts for `dj` too.

use crate::{Control, DeckControl};
use anyhow::{Context as _, bail, ensure};
use engine::{DeckCommand, DeckId, Moment, Pace, Step, range};
use std::{
    collections::HashMap,
    ops::{Range, RangeInclusive},
    slice,
};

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

/// A move, as it is written.
struct Move {
    act: Act,
    control: Control,
    pace: Pace,
    /// Where it puts a slider.
    fraction: Option<f32>,
    /// After how many beats it goes back.
    held: Option<f64>,
}

impl Move {
    fn new(deck: DeckId, control: DeckControl, command: DeckCommand) -> Self {
        Self {
            act: Act::Step(Step::Deck(deck, command)),
            control: Control::Deck(deck, control),
            pace: Pace::AT_ONCE,
            fraction: None,
            held: None,
        }
    }
}

/// A line, and the move it was written as if it is one.
type Draft = (Line, Option<Move>);

/// Everything a track has, with an example of what may follow it under `prepare`, and in a move.
const PARTS: [(&str, Option<&str>, Option<&str>); 15] = [
    ("play", None, Some("on, or off")),
    ("jump", None, Some("to 2:25")),
    ("roll", None, Some("1/2 beat for 1 bar")),
    ("cue", Some("at 2:25"), None),
    ("sync", Some("to somebody"), Some("to somebody, or off")),
    ("loop", Some("4 beats"), Some("4 beats, or off")),
    ("bpm", Some("to 127.5"), Some("to 127.5 over 2 bars")),
    (
        "key",
        Some("to +5 semitones"),
        Some("to +5 semitones, or to +5 semitones for 1 bar"),
    ),
    ("trim", Some("to -3db"), Some("to -3db over 2 bars")),
    ("high", Some(EQ_AT), Some(EQ_TO)),
    ("mid", Some(EQ_AT), Some(EQ_TO)),
    ("low", Some(EQ_AT), Some(EQ_TO)),
    ("filter", Some("to +40%"), Some("to +40% over 2 bars")),
    ("echo", Some("to 50%"), Some("to 50% over 2 bars")),
    (
        "fader",
        Some("to 80%, or to off"),
        Some("to 80% over 2 bars, or snap to full"),
    ),
];
const EQ_AT: &str = "to -6db, or to off";
const EQ_TO: &str = "to -6db over 2 bars, or snap to flat";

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

    fn read_move(&self, words: &[&str]) -> anyhow::Result<Move> {
        let (control, value) = words.split_first().context("nothing to do")?;
        if *control == "crossfader" {
            return slide(Control::Crossfader, value, false)
                .context("it is written such as: crossfader to center over 2 bars, or snap to a");
        }
        let (name, part) = control.split_once('.').context(
            "a move starts with crossfader, or a track and what it has, such as future.low",
        )?;
        let deck = self.deck_called(name)?;
        let (_, setting, example) = part_called(part)?;
        let example = example.with_context(|| {
            let setting = setting.unwrap_or_default();
            format!("it is only written under `prepare`, such as: {part} {setting}")
        })?;
        self.set(deck, part, value, false)
            .with_context(|| format!("it is written such as: {control} {example}"))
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

    fn setting(&self, deck: DeckId, words: &[&str]) -> anyhow::Result<Move> {
        let (part, value) = words.split_first().context("nothing to do")?;
        let (_, example, _) = part_called(part)?;
        let example = example.with_context(|| {
            format!("{part} is a move, which is indented under the moment it happens")
        })?;
        self.set(deck, part, value, true)
            .with_context(|| format!("it is written such as: {part} {example}"))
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

    /// What it does to follow one of `PARTS` with `words`.
    fn set(
        &self,
        deck: DeckId,
        part: &str,
        words: &[&str],
        is_setting: bool,
    ) -> anyhow::Result<Move> {
        let (command, control) = match (part, words) {
            ("play", [value]) => (DeckCommand::Play(is_on(value)?), DeckControl::Play),
            ("sync", ["off"]) => (DeckCommand::Sync(false), DeckControl::Sync),
            ("sync", ["to", name]) => {
                ensure!(
                    self.deck_called(name)? != deck,
                    "it can only follow the track on the other deck"
                );
                (DeckCommand::Sync(true), DeckControl::Sync)
            }
            ("cue", ["at", time]) => (DeckCommand::CueBeat(clock(time)?), DeckControl::Cue),
            ("jump", ["to", time]) => (DeckCommand::SeekBeat(clock(time)?), DeckControl::Overview),
            ("loop", ["off"]) => (DeckCommand::Loop(None), DeckControl::Loop),
            ("loop", length) => (DeckCommand::Loop(Some(round(length)?)), DeckControl::Loop),
            ("roll", [value, unit, "for", time @ ..]) => {
                let command = DeckCommand::Roll(Some(round(&[value, unit])?));
                return Ok(Move {
                    held: Some(beats(time)?),
                    ..Move::new(deck, DeckControl::Loop, command)
                });
            }
            ("bpm", words) => {
                const ANY: RangeInclusive<f64> = 20.0..=300.0;
                let (bpm, pace, held) = destination(words, is_setting)?;
                ensure!(held.is_none(), "a tempo cannot be held `for` a while");
                let tempo = bpm.parse().ok().filter(|bpm| ANY.contains(bpm));
                let tempo = tempo.with_context(|| format!("not a tempo: {bpm}"))?;
                return Ok(Move {
                    pace,
                    ..Move::new(deck, DeckControl::Tempo, DeckCommand::Bpm(tempo, pace))
                });
            }
            _ => {
                let mut sliders = DeckControl::ALL.into_iter();
                let slider = sliders.find(|slider| slider.name() == part);
                let control = Control::Deck(deck, slider.context("not understood")?);
                return slide(control, words, is_setting);
            }
        };
        Ok(Move::new(deck, control, command))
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

fn part_called(name: &str) -> anyhow::Result<(&str, Option<&str>, Option<&str>)> {
    let known = PARTS.into_iter().find(|(part, ..)| *part == name);
    known.with_context(|| {
        let parts = PARTS.map(|(part, ..)| part).join(", ");
        format!("a track has no {name}, only {parts}")
    })
}

fn slide(control: Control, words: &[&str], is_setting: bool) -> anyhow::Result<Move> {
    let is_key = matches!(control, Control::Deck(_, DeckControl::Key));
    ensure!(
        !is_key || !words.contains(&"over"),
        "the key only changes at once"
    );
    // So it does not have to say that it does.
    let has_no_pace = is_setting || (is_key && !words.contains(&"for"));
    let (value, pace, held) = destination(words, has_no_pace)?;
    let fraction = control.fraction_showing(&value)?;
    let step = control.step(fraction, pace).context("it does not slide")?;
    Ok(Move {
        act: Act::Step(step),
        control,
        pace,
        fraction: Some(fraction),
        held,
    })
}

/// Where a slider goes, how fast, and for how many beats if it does not stay.
fn destination(words: &[&str], has_no_pace: bool) -> anyhow::Result<(String, Pace, Option<f64>)> {
    let how = words.iter().position(|word| ["over", "for"].contains(word));
    match (words, how) {
        (["to", value @ ..], None) if has_no_pace => Ok((value.join(" "), Pace::AT_ONCE, None)),
        _ if has_no_pace => bail!("it needs `to` and a value, and nothing else"),
        (["snap", "to", value @ ..], None) => Ok((value.join(" "), Pace::AT_ONCE, None)),
        (["to", ..], Some(at)) => {
            let (value, time) = (words[1..at].join(" "), &words[at + 1..]);
            match words[at] {
                "over" => Ok((value, length(time)?, None)),
                _ => Ok((value, Pace::AT_ONCE, Some(beats(time)?))),
            }
        }
        (["to", ..], None) => bail!("say `over` how long, or `snap to` if it goes at once"),
        _ => bail!("it needs `to` and a value"),
    }
}

/// How many beats to go over again.
fn round(words: &[&str]) -> anyhow::Result<f64> {
    let beats = beats(words)?;
    ensure!(
        range::LOOP.contains(&beats),
        "a loop is from 1/32 beat to 16 bars long"
    );
    Ok(beats)
}

/// A length that is not in seconds.
fn beats(words: &[&str]) -> anyhow::Result<f64> {
    match length(words)? {
        Pace::Beats(beats) => Ok(beats),
        _ => bail!("this length is in bars or beats"),
    }
}

fn deck_named(name: &str) -> Option<DeckId> {
    match name {
        "a" => Some(DeckId::A),
        "b" => Some(DeckId::B),
        _ => None,
    }
}

fn is_on(value: &str) -> anyhow::Result<bool> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => bail!("it cannot be {value}"),
    }
}

/// `16 beats`, `1/2 beat`, `4 bars` or `3 seconds`.
fn length(words: &[&str]) -> anyhow::Result<Pace> {
    const BEATS_IN_A_BAR: f64 = 4.0;
    let [value, unit] = words else {
        bail!("a length is such as 8 bars, 1/2 beat or 1.5 seconds");
    };
    let value = number(value)?;
    match *unit {
        "beat" | "beats" => Ok(Pace::Beats(value)),
        "bar" | "bars" => Ok(Pace::Beats(value * BEATS_IN_A_BAR)),
        "second" | "seconds" => Ok(Pace::Seconds(value)),
        _ => bail!("a length is in bars, beats or seconds, not {unit}"),
    }
}

/// More than nothing, and perhaps written as a fraction.
fn number(text: &str) -> anyhow::Result<f64> {
    let value = match text.split_once('/') {
        Some((over, under)) => Some((over.parse::<f64>().ok(), under.parse::<f64>().ok()))
            .and_then(|(over, under)| Some(over? / under?)),
        None => text.parse().ok(),
    };
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .with_context(|| format!("{text} is not a length"))
}

/// `2:25`, `2:25.5`, or only seconds.
fn clock(text: &str) -> anyhow::Result<f64> {
    let (minutes, seconds) = text.split_once(':').unwrap_or(("0", text));
    let minutes = minutes.parse::<u32>().ok();
    let seconds = seconds.parse::<f64>().ok();
    let seconds = seconds.filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
    let time = minutes.zip(seconds);
    time.map(|(minutes, seconds)| f64::from(minutes) * 60.0 + seconds)
        .with_context(|| format!("{text} is not a place in a track, such as 2:25"))
}

/// `2 bars, 8 times`, as beats and times.
fn repeats(words: &[&str]) -> Option<(f64, usize)> {
    let [value, unit, times, "times"] = words else {
        return None;
    };
    let beats = beats(&[value, unit.strip_suffix(',')?]).ok()?;
    let times = times
        .parse()
        .ok()
        .filter(|times| (1..=1_000).contains(times));
    Some(beats).zip(times)
}

/// The title of a section, if a line begins one.
pub(crate) fn section(line: &str) -> Option<&str> {
    quoted(line.strip_prefix("section ")?)
}

fn quoted(text: &str) -> Option<&str> {
    let text = text.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!text.is_empty() && !text.contains('"')).then_some(text)
}

/// Everything before a `#` that starts a word, unless it is in quotes.
pub fn without_comment(line: &str) -> &str {
    let starts = |(at, _): &(usize, &str)| {
        let before = &line[..*at];
        let is_quoted = before.matches('"').count() % 2 == 1;
        !is_quoted && (before.is_empty() || before.ends_with(char::is_whitespace))
    };
    let end = line.match_indices('#').find(starts);
    end.map_or(line, |(at, _)| &line[..at])
}

/// What a part of the text is, for showing it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Shade {
    /// Of the grammar, which says nothing by itself.
    Word,
    /// A track, or what is said of it, on this deck.
    Track(DeckId),
    Note,
}

/// Which parts of each line of a mix to show differently. A name belongs to the deck it was last
/// prepared on.
pub(crate) fn shades(text: &[String]) -> Vec<Vec<(Range<usize>, Shade)>> {
    const WORDS: [&str; 13] = [
        "after", "at", "beat", "deck", "every", "for", "on", "over", "prepare", "snap", "start",
        "then", "to",
    ];
    let mut names = [None::<&str>; 2];
    let shade = |line| {
        let code: &str = without_comment(line);
        let mut shades = Vec::new();
        let mut rest = code;
        if let Some((song, deck)) = code.rsplit_once(" on deck ")
            && let Some(deck) = deck_named(deck.trim())
            && let Some(song) = song.strip_prefix("prepare ")
        {
            names[deck as usize] = song.split_whitespace().next();
            shades.push((0.."prepare".len(), Shade::Word));
            shades.push(("prepare ".len()..code.len(), Shade::Track(deck)));
            rest = "";
        }
        let mut words = rest.split_whitespace().peekable();
        while let Some(word) = words.next() {
            let start = word.as_ptr() as usize - line.as_ptr() as usize;
            let name = word.split('.').next().unwrap_or(word);
            let on = |deck: &DeckId| names[*deck as usize] == Some(name);
            // `play on` says something, and `on beat 3` does not.
            let is_value = word == "on" && words.peek() != Some(&"beat");
            // So does `beat` after a number.
            let is_unit = word == "beat" && words.peek().is_none_or(|next| WORDS.contains(next));
            if let Some(deck) = DeckId::ALL.into_iter().find(on) {
                shades.push((start..start + name.len(), Shade::Track(deck)));
            } else if WORDS.contains(&word) && !is_value && !is_unit {
                shades.push((start..start + word.len(), Shade::Word));
            }
        }
        if code.len() < line.len() {
            shades.push((code.len()..line.len(), Shade::Note));
        }
        shades
    };
    text.iter().map(String::as_str).map(shade).collect()
}
