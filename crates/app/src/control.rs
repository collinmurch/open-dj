//! Every control a user can see, by one name shared by the interface, the keyboard and `dj`.

use crate::Edge;
use engine::{Band, Command, DeckCommand, DeckId, Snapshot, range};
use std::{fmt, ops::RangeInclusive, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Deck(DeckId, DeckControl),
    Crossfader,
    OpenFolder,
    /// The boundary between two panels.
    Edge(Edge),
    /// Opens the list of places a bus can play.
    Output(Bus),
    /// An entry in that list, counted from its top.
    Choice(usize),
    /// A library row, counted from the top of the list.
    Row(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bus {
    Main,
    Headphones,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeckControl {
    /// The whole deck, where a track can be dropped.
    Panel,
    /// The moving waveform, which can be pulled like a record.
    Waveform,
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
    pub const ALL: [Self; 14] = [
        Self::Panel,
        Self::Waveform,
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
            Self::Panel => "deck",
            Self::Waveform => "waveform",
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
            .chain([
                Self::Crossfader,
                Self::OpenFolder,
                Self::Output(Bus::Main),
                Self::Output(Bus::Headphones),
            ])
            .chain(Edge::ALL.map(Self::Edge))
    }

    /// Whether a button that switches something is lit. `None` for every other control.
    pub fn is_on(self, state: &Snapshot) -> Option<bool> {
        let Self::Deck(id, control) = self else {
            return None;
        };
        let deck = state.deck(id);
        match control {
            DeckControl::Play => Some(deck.playing && !deck.listening),
            DeckControl::Cue => Some(deck.listening),
            DeckControl::Sync => Some(deck.synced),
            DeckControl::Monitor => Some(deck.monitor),
            _ => None,
        }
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

    /// As `slide`, but gently where the engine knows how.
    pub fn ease(self, fraction: f32, state: &Snapshot) -> Option<Command> {
        Some(match self.slide(fraction, state)? {
            Command::Deck(id, DeckCommand::EqDb(band, db)) => {
                Command::Deck(id, DeckCommand::EaseEqDb(band, db))
            }
            Command::Deck(id, DeckCommand::Fader(level)) => {
                Command::Deck(id, DeckCommand::EaseFader(level))
            }
            Command::Deck(id, DeckCommand::TrimDb(db)) => {
                Command::Deck(id, DeckCommand::EaseTrimDb(db))
            }
            Command::Deck(id, DeckCommand::Tempo(tempo)) => {
                Command::Deck(id, DeckCommand::EaseTempo(tempo))
            }
            Command::Crossfader(position) => Command::EaseCrossfader(position),
            command => command,
        })
    }

    /// Whether one deck can give this to the other: the same part of the sound, on both.
    pub fn trades_with(self, other: Self) -> bool {
        use DeckControl::{Eq, Fader};
        matches!(
            (self, other),
            (Self::Deck(a, one @ (Eq(_) | Fader)), Self::Deck(b, two)) if a != b && one == two
        )
    }

    /// Where a double click or double tap returns a slider to.
    pub fn resting_fraction(self) -> Option<f32> {
        match self {
            Self::Crossfader | Self::Deck(_, DeckControl::Tempo | DeckControl::Trim) => Some(0.5),
            Self::Deck(_, DeckControl::Eq(_)) => Some(to_fraction(0.0, &widen(range::EQ_DB))),
            Self::Deck(_, DeckControl::Fader) => Some(1.0),
            _ => None,
        }
    }

    /// What a slider is set to, short enough to sit under it.
    pub fn value(self, state: &Snapshot) -> Option<String> {
        let Self::Deck(id, control) = self else {
            let toward_b = state.crossfader * 100.0;
            return (self == Self::Crossfader)
                .then(|| format!("A {:.0} · {toward_b:.0} B", 100.0 - toward_b));
        };
        let deck = state.deck(id);
        Some(match control {
            DeckControl::Tempo => format!("{:+.1}%", (deck.tempo - 1.0) * 100.0),
            DeckControl::Trim => format!("{:+.1}", deck.trim_db),
            DeckControl::Eq(band) => format!("{:+.1}", deck.eq_db[band as usize]),
            DeckControl::Fader => format!("{:.0}%", deck.fader * 100.0),
            _ => return None,
        })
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
            Self::OpenFolder => formatter.write_str("open_folder"),
            Self::Edge(edge) => formatter.write_str(edge.name()),
            Self::Output(Bus::Main) => formatter.write_str("output.main"),
            Self::Output(Bus::Headphones) => formatter.write_str("output.headphones"),
            Self::Choice(index) => write!(formatter, "choice.{index}"),
            Self::Row(index) => write!(formatter, "row.{index}"),
        }
    }
}

impl FromStr for Control {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> anyhow::Result<Self> {
        match name.split_once('.') {
            Some(("row", index)) => return Ok(Self::Row(index.parse()?)),
            Some(("choice", index)) => return Ok(Self::Choice(index.parse()?)),
            _ => {}
        }
        Self::all()
            .find(|control| control.to_string() == name)
            .ok_or_else(|| anyhow::anyhow!("no control named {name:?}; `dj map` lists them"))
    }
}
