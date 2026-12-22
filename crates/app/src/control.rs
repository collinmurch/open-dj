//! Every control a user can see, by one name shared by the interface, the keyboard and `dj`.

use engine::{Band, Command, DeckCommand, DeckId, Snapshot, range};
use std::{fmt, ops::RangeInclusive, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Deck(DeckId, DeckControl),
    Crossfader,
    /// A library row, counted from the top of the list.
    Row(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeckControl {
    Load,
    Play,
    Cue,
    Sync,
    Monitor,
    Overview,
    Tempo,
    Trim,
    Eq(Band),
    Fader,
}

impl DeckControl {
    pub const ALL: [Self; 12] = [
        Self::Load,
        Self::Play,
        Self::Cue,
        Self::Sync,
        Self::Monitor,
        Self::Overview,
        Self::Tempo,
        Self::Trim,
        Self::Eq(Band::Low),
        Self::Eq(Band::Mid),
        Self::Eq(Band::High),
        Self::Fader,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Play => "play",
            Self::Cue => "cue",
            Self::Sync => "sync",
            Self::Monitor => "monitor",
            Self::Overview => "overview",
            Self::Tempo => "tempo",
            Self::Trim => "trim",
            Self::Eq(Band::Low) => "low",
            Self::Eq(Band::Mid) => "mid",
            Self::Eq(Band::High) => "high",
            Self::Fader => "fader",
        }
    }
}

const TEMPO_SLIDER: RangeInclusive<f64> = 0.9..=1.1;

fn to_fraction(value: f64, range: &RangeInclusive<f64>) -> f32 {
    ((value - range.start()) / (range.end() - range.start())).clamp(0.0, 1.0) as f32
}

fn from_fraction(fraction: f32, range: &RangeInclusive<f64>) -> f64 {
    range.start() + f64::from(fraction) * (range.end() - range.start())
}

fn widen(range: RangeInclusive<f32>) -> RangeInclusive<f64> {
    f64::from(*range.start())..=f64::from(*range.end())
}

impl Control {
    pub fn all() -> impl Iterator<Item = Self> {
        DeckId::ALL
            .into_iter()
            .flat_map(|id| DeckControl::ALL.map(|control| Self::Deck(id, control)))
            .chain([Self::Crossfader])
    }

    /// Where a slider sits, from 0 (left or bottom) to 1. `None` for controls that are pressed.
    pub fn fraction(self, state: &Snapshot) -> Option<f32> {
        let Self::Deck(id, control) = self else {
            return (self == Self::Crossfader).then_some(state.crossfader);
        };
        let deck = state.deck(id);
        Some(match control {
            DeckControl::Overview => to_fraction(deck.position, &(0.0..=deck.duration.max(1e-9))),
            DeckControl::Tempo => to_fraction(deck.tempo, &TEMPO_SLIDER),
            DeckControl::Trim => to_fraction(deck.trim_db.into(), &widen(range::TRIM_DB)),
            DeckControl::Eq(band) => {
                to_fraction(deck.eq_db[band as usize].into(), &widen(range::EQ_DB))
            }
            DeckControl::Fader => deck.fader,
            _ => return None,
        })
    }

    /// The command that moves a slider to `fraction`.
    pub fn slide(self, fraction: f32, state: &Snapshot) -> Option<Command> {
        let fraction = fraction.clamp(0.0, 1.0);
        let Self::Deck(id, control) = self else {
            return (self == Self::Crossfader).then_some(Command::Crossfader(fraction));
        };
        let command = match control {
            DeckControl::Overview => {
                DeckCommand::SeekSeconds(f64::from(fraction) * state.deck(id).duration)
            }
            DeckControl::Tempo => DeckCommand::Tempo(from_fraction(fraction, &TEMPO_SLIDER)),
            DeckControl::Trim => {
                DeckCommand::TrimDb(from_fraction(fraction, &widen(range::TRIM_DB)) as f32)
            }
            DeckControl::Eq(band) => {
                DeckCommand::EqDb(band, from_fraction(fraction, &widen(range::EQ_DB)) as f32)
            }
            DeckControl::Fader => DeckCommand::Fader(fraction),
            _ => return None,
        };
        Some(Command::Deck(id, command))
    }

    /// Where a double click returns a slider to.
    pub fn resting_fraction(self) -> Option<f32> {
        match self {
            Self::Crossfader | Self::Deck(_, DeckControl::Tempo | DeckControl::Trim) => Some(0.5),
            Self::Deck(_, DeckControl::Eq(_)) => Some(to_fraction(0.0, &widen(range::EQ_DB))),
            Self::Deck(_, DeckControl::Fader) => Some(1.0),
            _ => None,
        }
    }

    pub fn is_horizontal(self) -> bool {
        matches!(
            self,
            Self::Crossfader | Self::Deck(_, DeckControl::Overview)
        )
    }
}

impl fmt::Display for Control {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Deck(DeckId::A, control) => write!(formatter, "a.{}", control.name()),
            Self::Deck(DeckId::B, control) => write!(formatter, "b.{}", control.name()),
            Self::Crossfader => formatter.write_str("crossfader"),
            Self::Row(index) => write!(formatter, "row.{index}"),
        }
    }
}

impl FromStr for Control {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> anyhow::Result<Self> {
        if let Some(index) = name.strip_prefix("row.") {
            return Ok(Self::Row(index.parse()?));
        }
        Self::all()
            .find(|control| control.to_string() == name)
            .ok_or_else(|| anyhow::anyhow!("no control named {name:?}; `dj map` lists them"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyAction {
    Press(Control),
    /// Bends the speed for as long as the key is down.
    Nudge(DeckId, f64),
    JumpBeats(DeckId, f64),
    Crossfade(f32),
    MoveSelection(isize),
    OpenFolder,
}

const fn press(deck: DeckId, control: DeckControl) -> KeyAction {
    KeyAction::Press(Control::Deck(deck, control))
}

/// Deck A under the left hand, deck B mirrored under the right.
pub const KEYMAP: [(&str, KeyAction); 24] = {
    use DeckControl::*;
    use DeckId::*;
    use KeyAction::*;
    [
        ("1", press(A, Load)),
        ("q", press(A, Cue)),
        ("w", press(A, Play)),
        ("e", press(A, Sync)),
        ("d", press(A, Monitor)),
        ("a", Nudge(A, -0.04)),
        ("s", Nudge(A, 0.04)),
        ("z", JumpBeats(A, -4.0)),
        ("x", JumpBeats(A, 4.0)),
        ("0", press(B, Load)),
        ("p", press(B, Cue)),
        ("o", press(B, Play)),
        ("i", press(B, Sync)),
        ("k", press(B, Monitor)),
        ("l", Nudge(B, -0.04)),
        (";", Nudge(B, 0.04)),
        (".", JumpBeats(B, -4.0)),
        ("/", JumpBeats(B, 4.0)),
        ("c", Crossfade(0.0)),
        ("b", Crossfade(0.5)),
        ("m", Crossfade(1.0)),
        ("up", MoveSelection(-1)),
        ("down", MoveSelection(1)),
        ("cmd-o", OpenFolder),
    ]
};
