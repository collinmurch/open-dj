//! The language that mixes are written in, and scripts for `dj` too.

use crate::{Control, DeckControl};
use anyhow::{Context as _, bail, ensure};
use engine::{DeckCommand, DeckId, Moment, Pace, Step, range};
use std::ops::RangeInclusive;

/// How far off lengths may be that should add up, such as thirds of a bar.
pub(crate) const NEARLY: f64 = 1e-6;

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

impl Line {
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
}

/// An act, with the control that shows it and how long that takes.
type Shown = (Act, Option<(Control, Pace)>);

/// Everything a track has, and an example of what may follow it.
const PARTS: [(&str, &str); 17] = [
    ("play", "on, or off"),
    ("sync", "on, or off"),
    ("monitor", "on, or off"),
    ("cue", "at 2:25"),
    ("jump", "to 2:25"),
    ("loop", "4 beats, or off"),
    ("roll", "1/2 beat, or off"),
    ("bpm", "to 127.5 over 2 bars"),
    ("tempo", "to +1.5% over 2 bars"),
    ("key", "to +5"),
    ("trim", "to -3db over 2 bars"),
    ("high", "to -6db over 2 bars, or off, or flat"),
    ("mid", "to -6db over 2 bars, or off, or flat"),
    ("low", "to -6db over 2 bars, or off, or flat"),
    ("filter", "to +40% over 2 bars, or center"),
    ("echo", "to 50% over 2 bars, or off"),
    ("fader", "to 80% over 2 bars, or off, or full"),
];

impl Parser {
    pub const LANGUAGE: &str = "\
prepare NAME TITLE on deck a|b  put a track on a deck, with every slider where it rests, and call it
                                NAME from then on; part of a title will do. Lines indented under it
                                are about that track, and need no NAME
at NAME TIME                    when that track reaches the beat nearest TIME, such as 2:25
after LENGTH                    that long after the last moment, such as 8 bars, 1/2 beat or 1.5
                                seconds. Nothing waits for what is still moving `over` a while
every LENGTH, N times           repeat the lines indented under it, starting that long apart. Only
                                these three take time
NAME.play on|off                also .sync, to follow the other deck's beats, and .monitor
NAME.cue at TIME                get ready to play from the beat nearest TIME
NAME.jump to TIME               go to the beat nearest TIME while playing
NAME.loop LENGTH|off            go round that much again and again
NAME.roll LENGTH|off            the same, but off returns to where the track would have been
NAME.key to SEMITONES           sound that much higher or lower, such as +5, at the same speed
NAME.SLIDER to VALUE [over LENGTH]
                                tempo, trim, high, mid, low, filter, echo or fader; also NAME.bpm.
                                VALUE is as the control shows it, such as 80%, -6db or +1.5%; or off,
                                or flat for high, mid and low, center for a filter, full for a fader.
                                Without `over` it moves at once
crossfader to VALUE [over LENGTH]
                                VALUE is a, b or center, or how far towards b, such as 80%";

    /// What numbered lines of text do.
    pub fn parse<'a>(
        &mut self,
        text: impl IntoIterator<Item = (usize, &'a str)>,
    ) -> anyhow::Result<Vec<Line>> {
        let rows = text.into_iter().filter_map(Row::new).collect::<Vec<_>>();
        self.block(&rows, None)
    }

    /// `prepared` is the deck that lines without a NAME are about.
    fn block(
        &mut self,
        mut rows: &[Row<'_>],
        prepared: Option<DeckId>,
    ) -> anyhow::Result<Vec<Line>> {
        let mut lines = Vec::new();
        while let Some((first, rest)) = rows.split_first() {
            let under = rest.iter().take_while(|row| row.indent > first.indent);
            let (under, after) = rest.split_at(under.count());
            rows = after;
            let place = || first.place();
            let line = |(act, shows)| Line {
                act,
                shows,
                row: first.number,
            };
            let words = first.text.split_whitespace().collect::<Vec<_>>();
            match words.as_slice() {
                ["prepare", ..] => {
                    let (deck, acts) = self.prepare(first.text).with_context(place)?;
                    lines.extend(acts.into_iter().map(line));
                    lines.extend(self.block(under, Some(deck))?);
                }
                ["every", repeated @ ..] => {
                    let (beats, times) = repeats(repeated)
                        .context("it is written such as: every 2 bars, 8 times")
                        .with_context(place)?;
                    let mut round = self.block(under, prepared)?;
                    let rest = rest_of_round(&round, beats, under)?;
                    round.push(line((Act::Step(Step::Wait(Moment::Beats(rest))), None)));
                    lines.extend(vec![round; times].concat());
                }
                words => {
                    lines.push(line(self.step(words, prepared).with_context(place)?));
                    lines.extend(self.block(under, prepared)?);
                }
            }
        }
        Ok(lines)
    }

    fn step(&self, words: &[&str], prepared: Option<DeckId>) -> anyhow::Result<Shown> {
        let (step, shows) = match words {
            ["at", name, time] => {
                let moment = Moment::Reaches(self.deck_called(name)?, clock(time)?);
                (Step::Wait(moment), None)
            }
            ["after", time @ ..] => {
                let moment = match length(time)? {
                    Pace::Beats(beats) => Moment::Beats(beats),
                    Pace::Seconds(seconds) => Moment::Seconds(seconds),
                    Pace::Gentle => bail!("after how long?"),
                };
                (Step::Wait(moment), None)
            }
            ["crossfader", to @ ..] => {
                let (step, pace) = slide(Control::Crossfader, to)
                    .context("it is written such as: crossfader to center over 2 bars")?;
                (step, Some((Control::Crossfader, pace)))
            }
            [control, value @ ..] => {
                let (deck, part) = match (control.split_once('.'), prepared) {
                    (Some((name, part)), _) => (self.deck_called(name)?, part),
                    (None, Some(deck)) => (deck, *control),
                    (None, None) => bail!(
                        "a line starts with prepare, at, after, every, crossfader, or a track and \
                         what it has, such as future.low"
                    ),
                };
                let known = PARTS.iter().find(|(known, _)| *known == part);
                let (_, example) = known.with_context(|| {
                    let parts = PARTS.map(|(part, _)| part).join(", ");
                    format!("a track has no {part}, only {parts}")
                })?;
                let (step, control, pace) = set(deck, part, value)
                    .with_context(|| format!("it is written such as: {} {example}", words[0]))?;
                (step, Some((control, pace)))
            }
            [] => bail!("nothing to do"),
        };
        Ok((Act::Step(step), shows))
    }

    fn prepare(&mut self, line: &str) -> anyhow::Result<(DeckId, Vec<Shown>)> {
        const EXAMPLE: &str = "it is written such as: prepare future \"Future Avenue\" on deck a";
        let (song, deck) = line.rsplit_once(" on deck ").context(EXAMPLE)?;
        let deck = deck_named(deck.trim()).context("the decks are a and b")?;
        let song = song.trim_start_matches("prepare").trim_start();
        let (name, title) = song.split_once(char::is_whitespace).context(EXAMPLE)?;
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

        let title = title.trim().trim_matches('"').to_owned();
        let panel = Control::Deck(deck, DeckControl::Panel);
        let load = (Act::Load(deck, title), Some((panel, Pace::Gentle)));
        let sliders = DeckControl::ALL.into_iter().filter_map(|control| {
            let control = Control::Deck(deck, control);
            let step = control.slide(control.resting_fraction()?, Pace::AT_ONCE)?;
            Some((Act::Step(step), None))
        });
        Ok((deck, [load].into_iter().chain(sliders).collect()))
    }

    fn deck_called(&self, name: &str) -> anyhow::Result<DeckId> {
        let named = |deck: &DeckId| self.names[*deck as usize].as_deref() == Some(name);
        deck_named(name)
            .or_else(|| DeckId::ALL.into_iter().find(named))
            .with_context(|| format!("no track called {name} is on a deck here"))
    }
}

/// How many beats are left after a round of what is repeated, until the next.
fn rest_of_round(round: &[Line], beats: f64, rows: &[Row<'_>]) -> anyhow::Result<f64> {
    let mut rest = beats;
    for line in round {
        let mistake = match line.act {
            Act::Step(Step::Wait(Moment::Beats(beats))) => {
                rest -= beats;
                (rest < -NEARLY).then_some("that is longer than it is repeated in")
            }
            Act::Step(Step::Wait(_)) => Some("what is repeated can only wait for bars and beats"),
            _ => None,
        };
        if let Some(mistake) = mistake {
            let row = rows.iter().find(|row| row.number == line.row);
            bail!("{}: {mistake}", row.map(Row::place).unwrap_or_default());
        }
    }
    Ok(rest.max(0.0))
}

/// What it does to follow one of `PARTS` with `words`, and the control that shows it.
fn set(deck: DeckId, part: &str, words: &[&str]) -> anyhow::Result<(Step, Control, Pace)> {
    let (command, control) = match (part, words) {
        ("play", [value]) => (DeckCommand::Play(is_on(value)?), DeckControl::Play),
        ("sync", [value]) => (DeckCommand::Sync(is_on(value)?), DeckControl::Sync),
        ("monitor", [value]) => (DeckCommand::Monitor(is_on(value)?), DeckControl::Monitor),
        ("cue", ["at", time]) => (DeckCommand::CueBeat(clock(time)?), DeckControl::Cue),
        ("jump", ["to", time]) => (DeckCommand::SeekBeat(clock(time)?), DeckControl::Overview),
        ("loop", length) => (DeckCommand::Loop(repeat(length)?), DeckControl::Loop),
        ("roll", length) => (DeckCommand::Roll(repeat(length)?), DeckControl::Loop),
        ("bpm", ["to", bpm, over @ ..]) => {
            const ANY: RangeInclusive<f64> = 20.0..=300.0;
            let tempo = bpm.parse().ok().filter(|bpm| ANY.contains(bpm));
            let bpm = tempo.with_context(|| format!("not a tempo: {bpm}"))?;
            let pace = pace(over)?;
            let step = Step::Deck(deck, DeckCommand::Bpm(bpm, pace));
            return Ok((step, Control::Deck(deck, DeckControl::Tempo), pace));
        }
        _ => {
            let mut sliders = DeckControl::ALL.into_iter();
            let slider = sliders.find(|slider| slider.name() == part);
            let control = Control::Deck(deck, slider.context("not understood")?);
            let (step, pace) = slide(control, words)?;
            return Ok((step, control, pace));
        }
    };
    let step = Step::Deck(deck, command);
    Ok((step, Control::Deck(deck, control), Pace::AT_ONCE))
}

fn slide(control: Control, words: &[&str]) -> anyhow::Result<(Step, Pace)> {
    let ["to", value, over @ ..] = words else {
        bail!("it needs `to` and a value");
    };
    let pace = pace(over)?;
    let step = control
        .fraction_showing(value)
        .and_then(|fraction| control.slide(fraction, pace))
        .with_context(|| format!("it cannot go to {value}"))?;
    let is_key = matches!(control, Control::Deck(_, DeckControl::Key));
    ensure!(
        !is_key || pace == Pace::AT_ONCE,
        "the key only changes at once"
    );
    Ok((step, pace))
}

fn pace(over: &[&str]) -> anyhow::Result<Pace> {
    match over {
        [] => Ok(Pace::AT_ONCE),
        ["over", time @ ..] => length(time),
        _ => bail!("after a value there can only be `over` and a length"),
    }
}

/// How many beats to go over again, if any.
fn repeat(words: &[&str]) -> anyhow::Result<Option<f64>> {
    if words == ["off"] {
        return Ok(None);
    }
    match length(words)? {
        Pace::Beats(beats) if range::LOOP.contains(&beats) => Ok(Some(beats)),
        _ => bail!("a loop is from 1/32 beat to 16 bars long"),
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
    let Pace::Beats(beats) = length(&[value, unit.strip_suffix(',')?]).ok()? else {
        return None;
    };
    let times = times
        .parse()
        .ok()
        .filter(|times| (1..=1_000).contains(times));
    (beats > 0.0).then_some(beats).zip(times)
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
