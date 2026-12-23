//! Every control a user can see, by one name shared by the interface, the keyboard and `dj`.

use crate::Edge;
use engine::{Band, Command, DeckCommand, DeckId, Pace, Snapshot, Step, range};
use std::{fmt, ops::RangeInclusive, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Deck(DeckId, DeckControl),
    Crossfader,
    OpenFolder,
    /// Puts away the mix being performed.
    StopMix,
    /// The boundary between two panels.
    Edge(Edge),
    /// Opens the list of places a bus can play.
    Output(Bus),
    /// An entry in that list, counted from its top.
    Choice(usize),
    /// A library row, counted from the top of the list.
    Row(usize),
    /// A line of the mix being performed, counted from 1, as in the messages about them.
    Line(usize),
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
    /// Beside the library row it would load.
    Load,
    Play,
    Cue,
    Sync,
    Monitor,
    Overview,
    Tempo,
    Trim,
    Eq(Band),
    /// Takes away the highs one way, and the lows the other.
    Filter,
    /// Repeats the last beat, fading, even after the deck is silenced.
    Echo,
    Fader,
    Loop,
    /// Higher or lower, at the same speed.
    Key,
}

impl DeckControl {
    pub const ALL: [Self; 18] = [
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
        Self::Filter,
        Self::Echo,
        Self::Fader,
        Self::Loop,
        Self::Key,
    ];

    pub(crate) fn name(self) -> &'static str {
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
            Self::Filter => "filter",
            Self::Echo => "echo",
            Self::Fader => "fader",
            Self::Loop => "loop",
            Self::Key => "key",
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
                Self::StopMix,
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
            DeckControl::Loop => Some(deck.looping.is_some()),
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
            DeckControl::Filter => to_fraction(deck.filter.into(), &widen(range::FILTER)),
            DeckControl::Echo => deck.echo,
            DeckControl::Fader => deck.fader,
            DeckControl::Key => to_fraction(deck.key, &range::KEY),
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
            DeckControl::Filter => {
                DeckCommand::Filter(from_fraction(fraction, &widen(range::FILTER)) as f32)
            }
            DeckControl::Echo => DeckCommand::Echo(fraction),
            DeckControl::Fader => DeckCommand::Fader(fraction),
            DeckControl::Key => DeckCommand::Key(from_fraction(fraction, &range::KEY)),
            _ => return None,
        };
        Some(Command::Deck(id, command))
    }

    /// As `slide`, but gradually, for sliders that can. The key only goes in steps.
    pub fn ease(self, fraction: f32, pace: Pace) -> Option<Step> {
        let fraction = fraction.clamp(0.0, 1.0);
        let Self::Deck(id, control) = self else {
            return (self == Self::Crossfader).then_some(Step::Crossfader(fraction, pace));
        };
        let command = match control {
            DeckControl::Tempo => {
                DeckCommand::EaseTempo(from_fraction(fraction, &TEMPO_SLIDER), pace)
            }
            DeckControl::Trim => {
                let db = from_fraction(fraction, &widen(range::TRIM_DB)) as f32;
                DeckCommand::EaseTrimDb(db, pace)
            }
            DeckControl::Eq(band) => {
                let db = from_fraction(fraction, &widen(range::EQ_DB)) as f32;
                DeckCommand::EaseEqDb(band, db, pace)
            }
            DeckControl::Filter => {
                let amount = from_fraction(fraction, &widen(range::FILTER)) as f32;
                DeckCommand::EaseFilter(amount, pace)
            }
            DeckControl::Echo => DeckCommand::EaseEcho(fraction, pace),
            DeckControl::Fader => DeckCommand::EaseFader(fraction, pace),
            DeckControl::Key => DeckCommand::Key(from_fraction(fraction, &range::KEY)),
            _ => return None,
        };
        Some(Step::Deck(id, command))
    }

    /// The fraction at which a slider shows `text`, in its own unit, or that a word for it means.
    pub fn fraction_showing(self, text: &str) -> Option<f32> {
        use DeckControl::{Echo, Eq, Fader, Filter};
        match (self, text) {
            (Self::Deck(_, Eq(_)), "flat")
            | (Self::Deck(_, Filter) | Self::Crossfader, "center")
            | (Self::Deck(_, Fader), "full") => return self.resting_fraction(),
            (Self::Deck(_, Eq(_) | Fader | Echo), "off") | (Self::Crossfader, "a") => {
                return Some(0.0);
            }
            (Self::Crossfader, "b") => return Some(1.0),
            _ => {}
        }
        let is_unit = |character: char| character == '%' || character.is_alphabetic();
        let (amount, unit) = text.split_at(text.find(is_unit).unwrap_or(text.len()));
        let amount = amount.parse::<f64>().ok()?;
        let (amount, range) = match (self, unit) {
            (Self::Deck(_, DeckControl::Key), "") if amount.fract() == 0.0 => (amount, range::KEY),
            (Self::Deck(_, DeckControl::Trim), "db") => (amount, widen(range::TRIM_DB)),
            (Self::Deck(_, DeckControl::Eq(_)), "db") => (amount, widen(range::EQ_DB)),
            (Self::Deck(_, DeckControl::Tempo), "%") => (1.0 + amount / 100.0, TEMPO_SLIDER),
            (Self::Deck(_, DeckControl::Filter), "%") => (amount / 100.0, widen(range::FILTER)),
            (Self::Crossfader | Self::Deck(_, DeckControl::Echo | DeckControl::Fader), "%") => {
                (amount / 100.0, 0.0..=1.0)
            }
            _ => return None,
        };
        range.contains(&amount).then(|| to_fraction(amount, &range))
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
            Self::Crossfader
            | Self::Deck(
                _,
                DeckControl::Tempo | DeckControl::Trim | DeckControl::Filter | DeckControl::Key,
            ) => Some(0.5),
            Self::Deck(_, DeckControl::Echo) => Some(0.0),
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
            DeckControl::Filter => format!("{:+.0}%", deck.filter * 100.0),
            DeckControl::Echo => format!("{:.0}%", deck.echo * 100.0),
            DeckControl::Fader => format!("{:.0}%", deck.fader * 100.0),
            DeckControl::Key => format!("{:+.0}", deck.key),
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
            Self::StopMix => formatter.write_str("stop_mix"),
            Self::Edge(edge) => formatter.write_str(edge.name()),
            Self::Output(Bus::Main) => formatter.write_str("output.main"),
            Self::Output(Bus::Headphones) => formatter.write_str("output.headphones"),
            Self::Choice(index) => write!(formatter, "choice.{index}"),
            Self::Row(index) => write!(formatter, "row.{index}"),
            Self::Line(number) => write!(formatter, "line.{number}"),
        }
    }
}

impl FromStr for Control {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> anyhow::Result<Self> {
        match name.split_once('.') {
            Some(("row", index)) => return Ok(Self::Row(index.parse()?)),
            Some(("line", number)) => return Ok(Self::Line(number.parse()?)),
            Some(("choice", index)) => return Ok(Self::Choice(index.parse()?)),
            _ => {}
        }
        Self::all()
            .find(|control| control.to_string() == name)
            .ok_or_else(|| anyhow::anyhow!("no control named {name:?}; `dj map` lists them"))
    }
}
