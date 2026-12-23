//! The language mixes are written in, which `dj` scripts are written in too.

use crate::{Control, DeckControl};
use anyhow::{Context as _, bail, ensure};
use engine::{DeckCommand, DeckId, Moment, Pace, Step, range};
use std::ops::RangeInclusive;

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
    /// The song it loads, if it does.
    pub fn title(&self) -> Option<&str> {
        match &self.act {
            Act::Load(_, title) => Some(title),
            Act::Step(_) => None,
        }
    }

    pub(crate) fn waits(&self) -> bool {
        matches!(self.act, Act::Step(Step::Wait(_)))
    }
}

/// A mix, ready to perform.
#[derive(Clone, Debug)]
pub struct Mix {
    pub text: Vec<String>,
    pub lines: Vec<Line>,
}

impl Mix {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let text = text.lines().map(str::to_owned).collect::<Vec<_>>();
        let at = |row: usize| format!("line {}: {}", row + 1, text[row].trim());
        let mut parser = Parser::default();
        let mut lines = Vec::new();
        for (row, line) in text.iter().enumerate() {
            lines.extend(parser.line(line).with_context(|| at(row))?);
        }
        lines.extend(parser.finish());
        let mut progress = Progress::default();
        for line in &lines {
            progress.check(line).with_context(|| at(line.row))?;
        }
        Ok(Self { text, lines })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Looping {
    #[default]
    No,
    Loop,
    Roll,
}

/// How far a mix has got, as far as reading it can tell, to find what would go wrong.
#[derive(Debug, Default)]
struct Progress {
    playing: [bool; 2],
    looping: [Looping; 2],
    beats: f64,
    /// The sliders on their way somewhere, when they get there, and which row says so.
    moving: Vec<(Control, f64, usize)>,
}

impl Progress {
    fn check(&mut self, line: &Line) -> anyhow::Result<()> {
        match &line.act {
            Act::Load(deck, _) => {
                let is_playing = self.playing[*deck as usize];
                ensure!(!is_playing, "the last song on that deck is still playing");
                self.looping[*deck as usize] = Looping::No;
                let on_deck = |control| matches!(control, Control::Deck(id, _) if id == *deck);
                self.moving.retain(|(control, ..)| !on_deck(*control));
            }
            Act::Step(Step::Deck(deck, command)) => {
                let (playing, looping) = (
                    &mut self.playing[*deck as usize],
                    &mut self.looping[*deck as usize],
                );
                match command {
                    DeckCommand::Play(on) => *playing = *on,
                    DeckCommand::Loop(Some(_)) => *looping = Looping::Loop,
                    DeckCommand::Roll(Some(_)) => *looping = Looping::Roll,
                    DeckCommand::Loop(None) => *looping = Looping::No,
                    DeckCommand::Roll(None) => {
                        ensure!(*looping == Looping::Roll, "there is no roll to end");
                        *looping = Looping::No;
                    }
                    DeckCommand::CueBeat(_) => {
                        ensure!(!*playing, "it is playing, so it can only `jump to` a place");
                        *looping = Looping::No;
                    }
                    DeckCommand::SeekBeat(_) => {
                        ensure!(
                            *playing,
                            "it is not playing: `cue at` a place to start from it"
                        );
                        *looping = Looping::No;
                    }
                    _ => {}
                }
            }
            Act::Step(Step::Wait(Moment::Reaches(deck, _))) => {
                ensure!(
                    self.playing[*deck as usize],
                    "it never gets there, as it is not playing"
                );
                ensure!(
                    self.looping[*deck as usize] == Looping::No,
                    "it never gets there, as it is going round a loop"
                );
                self.moving.clear();
            }
            Act::Step(Step::Wait(Moment::Beats(beats))) => self.beats += beats,
            // How many beats go by depends on the songs.
            Act::Step(Step::Wait(Moment::Seconds(_))) => self.moving.clear(),
            Act::Step(Step::Crossfader(..)) => {}
        }
        if let Some((control, pace)) = line.shows {
            self.moving.retain(|(_, end, _)| *end > self.beats + NEARLY);
            let mut moving = self.moving.iter();
            if let Some((_, _, row)) = moving.find(|(moving, ..)| *moving == control) {
                bail!("it is still on its way, from line {}", row + 1);
            }
            if let Pace::Beats(beats) = pace {
                self.moving.push((control, self.beats + beats, line.row));
            }
        }
        Ok(())
    }
}

/// Reads lines in order, as what a line means can depend on those before it.
#[derive(Clone, Debug, Default)]
pub struct Parser {
    /// What each deck's track is called.
    names: [Option<String>; 2],
    /// The deck being prepared by lines indented further than this.
    preparing: Option<(usize, DeckId)>,
    /// What is being repeated, outermost first.
    rounds: Vec<Round>,
    /// How many lines have been read.
    row: usize,
}

/// An act, with the control that shows it and how long that takes.
type Shown = (Act, Option<(Control, Pace)>);

/// `every 2 bars, 8 times`, and the lines under it.
#[derive(Clone, Debug)]
struct Round {
    indent: usize,
    times: usize,
    lines: Vec<Line>,
    /// How many beats the lines leave until it starts again.
    rest: f64,
    row: usize,
}

impl Round {
    fn wait(&mut self, beats: f64) -> anyhow::Result<()> {
        self.rest -= beats;
        ensure!(self.rest > -NEARLY, "that is longer than it is repeated in");
        Ok(())
    }

    fn lines(self) -> Vec<Line> {
        let mut round = self.lines;
        round.push(Line {
            act: Act::Step(Step::Wait(Moment::Beats(self.rest.max(0.0)))),
            shows: None,
            row: self.row,
        });
        vec![round; self.times].concat()
    }
}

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
                                seconds. Only these two take time: nothing waits for what is still
                                moving `over` a while
every LENGTH, N times           repeat the lines indented under it, starting that long apart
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

    /// What one line does. Those to be repeated come once a line after them is not.
    pub fn line(&mut self, line: &str) -> anyhow::Result<Vec<Line>> {
        self.row += 1;
        let line = without_comment(line).trim_end();
        let words = line.split_whitespace().collect::<Vec<_>>();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let indent = line.len() - line.trim_start().len();
        self.preparing.take_if(|(outer, _)| indent <= *outer);
        let mut lines = self.end_rounds(indent);
        let row = self.row - 1;
        let acts = match words.as_slice() {
            ["prepare", ..] => self.prepare(line.trim_start(), indent)?,
            ["every", repeated @ ..] => {
                let (beats, times) =
                    repeats(repeated).context("it is written such as: every 2 bars, 8 times")?;
                if let Some(outer) = self.rounds.last_mut() {
                    outer.wait(beats * times as f64)?;
                }
                self.rounds.push(Round {
                    indent,
                    times,
                    lines: Vec::new(),
                    rest: beats,
                    row,
                });
                Vec::new()
            }
            words => vec![self.step(words)?],
        };
        if let (Some(round), [(Act::Step(Step::Wait(moment)), _)]) =
            (self.rounds.last_mut(), acts.as_slice())
        {
            let Moment::Beats(beats) = moment else {
                bail!("what is repeated can only wait for bars and beats");
            };
            round.wait(*beats)?;
        }
        let parsed = acts
            .into_iter()
            .map(|(act, shows)| Line { act, shows, row });
        match self.rounds.last_mut() {
            Some(round) => round.lines.extend(parsed),
            None => lines.extend(parsed),
        }
        Ok(lines)
    }

    /// What is still to be repeated, once there are no more lines.
    pub fn finish(&mut self) -> Vec<Line> {
        self.end_rounds(0)
    }

    fn end_rounds(&mut self, indent: usize) -> Vec<Line> {
        while let Some(round) = self.rounds.pop_if(|round| indent <= round.indent) {
            let lines = round.lines();
            match self.rounds.last_mut() {
                Some(outer) => outer.lines.extend(lines),
                None => return lines,
            }
        }
        Vec::new()
    }

    fn step(&self, words: &[&str]) -> anyhow::Result<Shown> {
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
                let (deck, part) = match (control.split_once('.'), self.preparing) {
                    (Some((name, part)), _) => (self.deck_called(name)?, part),
                    (None, Some((_, deck))) => (deck, *control),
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

    fn prepare(&mut self, line: &str, indent: usize) -> anyhow::Result<Vec<Shown>> {
        const EXAMPLE: &str = "it is written such as: prepare future \"Future Avenue\" on deck a";
        let (song, deck) = line.rsplit_once(" on deck ").context(EXAMPLE)?;
        let deck = deck_named(deck.trim()).context("the decks are a and b")?;
        let mut parts = song.splitn(3, char::is_whitespace).skip(1);
        let (name, title) = parts.next().zip(parts.next()).context(EXAMPLE)?;
        let named = |character: char| character.is_alphanumeric() || character == '_';
        ensure!(
            !name.is_empty() && name.chars().all(named) && deck_named(name).is_none(),
            "{name:?} cannot be a name: use letters, digits and _, and not only a or b"
        );
        ensure!(
            self.names[deck.other() as usize].as_deref() != Some(name),
            "the other deck's track is called {name} too"
        );
        self.names[deck as usize] = Some(name.to_owned());
        self.preparing = Some((indent, deck));

        let title = title.trim().trim_matches('"').to_owned();
        let panel = Control::Deck(deck, DeckControl::Panel);
        let load = (Act::Load(deck, title), Some((panel, Pace::Gentle)));
        let sliders = DeckControl::ALL.into_iter().filter_map(|control| {
            let control = Control::Deck(deck, control);
            let step = control.ease(control.resting_fraction()?, AT_ONCE)?;
            Some((Act::Step(step), None))
        });
        Ok([load].into_iter().chain(sliders).collect())
    }

    fn deck_called(&self, name: &str) -> anyhow::Result<DeckId> {
        let named = |deck: &DeckId| self.names[*deck as usize].as_deref() == Some(name);
        deck_named(name)
            .or_else(|| DeckId::ALL.into_iter().find(named))
            .with_context(|| format!("no track called {name} is on a deck here"))
    }
}

const AT_ONCE: Pace = Pace::Seconds(0.0);
/// How far off lengths may be that should add up, such as thirds of a bar.
const NEARLY: f64 = 1e-6;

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
            let step = Step::Deck(deck, DeckCommand::EaseBpm(bpm, pace));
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
    Ok((step, Control::Deck(deck, control), AT_ONCE))
}

fn slide(control: Control, words: &[&str]) -> anyhow::Result<(Step, Pace)> {
    let ["to", value, over @ ..] = words else {
        bail!("it needs `to` and a value");
    };
    let pace = pace(over)?;
    let step = control
        .fraction_showing(value)
        .and_then(|fraction| control.ease(fraction, pace))
        .with_context(|| format!("it cannot go to {value}"))?;
    let is_key = matches!(control, Control::Deck(_, DeckControl::Key));
    ensure!(!is_key || pace == AT_ONCE, "the key only changes at once");
    Ok((step, pace))
}

fn pace(over: &[&str]) -> anyhow::Result<Pace> {
    match over {
        [] => Ok(AT_ONCE),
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
