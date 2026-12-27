//! What can be asked of a track or the crossfader, and how that is written.

use super::{
    Act, Parser,
    words::{beats, clock, destination, is_on, round},
};
use crate::{Control, DeckControl};
use anyhow::{Context as _, ensure};
use engine::{DeckCommand, DeckId, Pace, Step};
use std::ops::RangeInclusive;

/// A move, as it is written.
pub(super) struct Move {
    pub(super) act: Act,
    pub(super) control: Control,
    pub(super) pace: Pace,
    /// Where it puts a slider.
    pub(super) fraction: Option<f32>,
    /// After how many beats it goes back.
    pub(super) held: Option<f64>,
}

impl Move {
    pub(super) fn new(deck: DeckId, control: DeckControl, command: DeckCommand) -> Self {
        Self {
            act: Act::Step(Step::Deck(deck, command)),
            control: Control::Deck(deck, control),
            pace: Pace::AT_ONCE,
            fraction: None,
            held: None,
        }
    }
}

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
    pub(super) fn read_move(&self, words: &[&str]) -> anyhow::Result<Move> {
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

    pub(super) fn setting(&self, deck: DeckId, words: &[&str]) -> anyhow::Result<Move> {
        let (part, value) = words.split_first().context("nothing to do")?;
        let (_, example, _) = part_called(part)?;
        let example = example.with_context(|| {
            format!("{part} is a move, which is indented under the moment it happens")
        })?;
        self.set(deck, part, value, true)
            .with_context(|| format!("it is written such as: {part} {example}"))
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
