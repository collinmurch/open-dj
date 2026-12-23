//! The language mixes are written in, which `dj` scripts are written in too.

use crate::{Control, DeckControl};
use anyhow::{Context as _, bail, ensure};
use engine::{DeckCommand, DeckId, Moment, Pace, Step, range};

/// What one line does.
#[derive(Clone, Debug)]
pub enum Act {
    /// Puts the track with this title on a deck.
    Load(DeckId, String),
    Step(Step),
}

#[derive(Clone, Debug)]
pub struct Line {
    pub act: Act,
    /// What to watch while it happens, and for how long it goes on.
    pub shows: Option<(Control, Pace)>,
    /// Where it is in the text, counted from 0.
    pub row: usize,
}

/// A mix, ready to perform.
#[derive(Clone, Debug)]
pub struct Mix {
    pub text: Vec<String>,
    pub lines: Vec<Line>,
}

impl Mix {
    /// The songs it needs, in order.
    pub fn titles(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().filter_map(|line| match &line.act {
            Act::Load(_, title) => Some(title.as_str()),
            Act::Step(_) => None,
        })
    }

    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let mut parser = Parser::default();
        let mut lines = Vec::new();
        for (row, line) in text.lines().enumerate() {
            let parsed = parser
                .line(line)
                .with_context(|| format!("line {}: {}", row + 1, line.trim()))?;
            lines.extend(parsed.map(|line| Line { row, ..line }));
        }
        Ok(Self {
            text: text.lines().map(str::to_owned).collect(),
            lines,
        })
    }
}

/// Reads lines in order, as the names tracks are loaded by last from one to the next.
#[derive(Clone, Debug, Default)]
pub struct Parser {
    /// What each deck's track is called.
    names: [Option<String>; 2],
    last_loaded: Option<DeckId>,
}

impl Parser {
    pub const LANGUAGE: &str = "\
load NAME TITLE                 put a track on the deck not loaded last, and call it NAME from then
                                on; if NAME is a or b, on that deck. Part of a title will do
NAME.play on|off                also .sync, to follow the other deck's beats, and .monitor
NAME.position TIME              go to the beat nearest TIME, such as 2:25
NAME.loop BEATS|off             repeat that much, such as 4 or 1/2
NAME.roll BEATS|off             the same, but off returns to where the track would have been
NAME.key SEMITONES              sound that much higher or lower, such as +5, at the same speed
NAME.SLIDER VALUE [over TIME]   tempo, trim, high, mid, low, filter, echo or fader; also NAME.bpm
crossfader VALUE [over TIME]    VALUE is as the control shows it, such as 80%, -6db or +1.5%; or from
                                0 to 1 along it; or off, for 0; or rest, where a double click puts it
wait TIME                       TIME is such as 8 bars, 1/2 beat or 1.5 seconds. Only waiting takes
                                time: other lines happen at once, though what they start may go on
wait until NAME TIME            until that track reaches the beat nearest TIME";

    /// `None` for a line that says nothing.
    pub fn line(&mut self, line: &str) -> anyhow::Result<Option<Line>> {
        let line = without_comment(line).trim();
        let words = line.split_whitespace().collect::<Vec<_>>();
        let (act, shows) = match words.as_slice() {
            [] => return Ok(None),
            ["load", name, _, ..] => {
                let title = line["load".len()..].trim_start()[name.len()..].trim();
                let title = title.trim_matches('"').to_owned();
                let deck = self.deck_for(name)?;
                let shows = Control::Deck(deck, DeckControl::Panel);
                (Act::Load(deck, title), Some((shows, Pace::Gentle)))
            }
            ["wait", "until", name, time] => {
                let moment = Moment::Reaches(self.deck_called(name)?, clock(time)?);
                (Act::Step(Step::Wait(moment)), None)
            }
            ["wait", time @ ..] => {
                let moment = match length(time)? {
                    Pace::Beats(beats) => Moment::Beats(beats),
                    Pace::Seconds(seconds) => Moment::Seconds(seconds),
                    Pace::Gentle => bail!("wait for how long?"),
                };
                (Act::Step(Step::Wait(moment)), None)
            }
            [control, value, over @ ..] => {
                let pace = match over {
                    [] => Pace::Seconds(0.0),
                    ["over", time @ ..] => length(time)?,
                    _ => bail!("after a value there can only be `over` and a time"),
                };
                let (step, control) = self.set(control, value, pace)?;
                (Act::Step(step), Some((control, pace)))
            }
            _ => bail!("not understood"),
        };
        Ok(Some(Line { act, shows, row: 0 }))
    }

    /// Which deck a track about to be loaded goes on.
    fn deck_for(&mut self, name: &str) -> anyhow::Result<DeckId> {
        let named = |character: char| character.is_alphanumeric() || character == '_';
        ensure!(
            name.chars().all(named) && name != "crossfader",
            "{name:?} cannot be a name: use letters, digits and _"
        );
        let next = self.last_loaded.map_or(DeckId::A, DeckId::other);
        let deck = deck_named(name).unwrap_or(next);
        ensure!(
            self.names[deck.other() as usize].as_deref() != Some(name),
            "the other deck's track is called {name} too"
        );
        self.names[deck as usize] = Some(name.to_owned());
        self.last_loaded = Some(deck);
        Ok(deck)
    }

    fn deck_called(&self, name: &str) -> anyhow::Result<DeckId> {
        let named = |deck: &DeckId| self.names[*deck as usize].as_deref() == Some(name);
        deck_named(name)
            .or_else(|| DeckId::ALL.into_iter().find(named))
            .with_context(|| format!("no track called {name} is on a deck here"))
    }

    fn set(&self, control: &str, value: &str, pace: Pace) -> anyhow::Result<(Step, Control)> {
        let Some((name, part)) = control.split_once('.') else {
            let control = control
                .parse()
                .with_context(|| format!("not understood: {control}"))?;
            return Ok((slide(control, value, pace)?, control));
        };
        let deck = self.deck_called(name)?;
        let at = |control| Control::Deck(deck, control);
        let (command, control) = match part {
            "bpm" => {
                let bpm = value.parse().context("such as 127 or 126.5")?;
                (DeckCommand::EaseBpm(bpm, pace), DeckControl::Tempo)
            }
            "position" => (DeckCommand::SeekBeat(clock(value)?), DeckControl::Overview),
            "play" => (DeckCommand::Play(is_on(value)?), DeckControl::Play),
            "sync" => (DeckCommand::Sync(is_on(value)?), DeckControl::Sync),
            "monitor" => (DeckCommand::Monitor(is_on(value)?), DeckControl::Monitor),
            "loop" => (DeckCommand::Loop(repeat(value)?), DeckControl::Loop),
            "roll" => (DeckCommand::Roll(repeat(value)?), DeckControl::Loop),
            "key" => {
                let semitones = value.parse().ok();
                let semitones = semitones.filter(|semitones| range::KEY.contains(semitones));
                let semitones = semitones.context("in semitones, such as +5 or -12")?;
                (DeckCommand::Key(semitones), DeckControl::Key)
            }
            _ => {
                let letter = ["a", "b"][deck as usize];
                let control = format!("{letter}.{part}").parse()?;
                return Ok((slide(control, value, pace)?, control));
            }
        };
        let gradual = matches!(command, DeckCommand::EaseBpm(..));
        ensure!(
            gradual || pace == Pace::Seconds(0.0),
            "{part} changes at once, not over time"
        );
        Ok((Step::Deck(deck, command), at(control)))
    }
}

/// How many beats to go over again, if any.
fn repeat(value: &str) -> anyhow::Result<Option<f64>> {
    (value != "off").then(|| number(value)).transpose()
}

fn slide(control: Control, value: &str, pace: Pace) -> anyhow::Result<Step> {
    let unit = ["%", "db"].into_iter().find(|unit| value.ends_with(unit));
    let fraction = match (value, unit) {
        ("off", _) => Some(0.0),
        ("rest", _) => control.resting_fraction(),
        (_, Some(unit)) => {
            let amount = value.trim_end_matches(unit).parse().ok();
            amount.and_then(|amount| control.fraction_showing(amount, unit))
        }
        (_, None) => value
            .parse()
            .ok()
            .filter(|value| (0.0..=1.0).contains(value)),
    };
    fraction
        .and_then(|fraction| control.ease(fraction, pace))
        .with_context(|| format!("{control} cannot be set to {value}"))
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
        _ => bail!("it can only be on or off"),
    }
}

/// `16 beats`, `1/2 beat`, `4 bars`, or `3 seconds`, which `3` also means.
fn length(words: &[&str]) -> anyhow::Result<Pace> {
    const BEATS_IN_A_BAR: f64 = 4.0;
    let (value, unit) = match words {
        [value] => (value, "seconds"),
        [value, unit] => (value, *unit),
        _ => bail!("a time is such as 8 bars, 1/2 beat or 1.5 seconds"),
    };
    let value = number(value)?;
    match unit {
        "beat" | "beats" => Ok(Pace::Beats(value)),
        "bar" | "bars" => Ok(Pace::Beats(value * BEATS_IN_A_BAR)),
        "second" | "seconds" => Ok(Pace::Seconds(value)),
        _ => bail!("time is in bars, beats or seconds, not {unit}"),
    }
}

/// Not negative, and perhaps written as a fraction.
fn number(text: &str) -> anyhow::Result<f64> {
    let value = match text.split_once('/') {
        Some((over, under)) => Some((over.parse::<f64>().ok(), under.parse::<f64>().ok()))
            .and_then(|(over, under)| Some(over? / under?)),
        None => text.parse().ok(),
    };
    value
        .filter(|value| value.is_finite() && *value >= 0.0)
        .with_context(|| format!("{text} is not a length"))
}

/// `2:25`, `2:25.5`, or only seconds.
fn clock(text: &str) -> anyhow::Result<f64> {
    let (minutes, seconds) = text.split_once(':').unwrap_or(("0", text));
    let minutes = minutes.parse::<u32>().ok();
    let time = minutes
        .zip(seconds.parse::<f64>().ok())
        .map(|(minutes, seconds)| f64::from(minutes) * 60.0 + seconds);
    time.filter(|time| time.is_finite() && *time >= 0.0)
        .with_context(|| format!("{text} is not a place in a track, such as 2:25"))
}

/// Everything before a `#` that starts a word. Titles may have others.
pub fn without_comment(line: &str) -> &str {
    let starts = |(at, _): &(usize, &str)| {
        line[..*at].is_empty() || line[..*at].ends_with(char::is_whitespace)
    };
    let end = line.match_indices('#').find(starts);
    end.map_or(line, |(at, _)| &line[..at])
}
