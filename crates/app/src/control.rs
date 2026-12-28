//! Every control a user can see, by one name shared by the interface, the keyboard and `dj`.

mod names;
mod scales;

use crate::{Edge, Tab};
use engine::{Band, Command, DeckCommand, DeckId, Pace, Snapshot, Step, range};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Deck(DeckId, DeckControl),
    Crossfader,
    /// How much of what the room hears is in the headphones.
    HeadphoneMix,
    /// In the list of headphones, while there are any.
    HeadphoneVolume,
    /// Plays or pauses everything: the mix being performed, or else the decks.
    PlayAll,
    /// Puts away the mix being performed.
    EjectMix,
    /// The same, on the tab of the mix.
    EjectTab,
    /// Beside the row of the mix it would perform, or edit.
    PlayMix,
    EditMix,
    /// Goes back to where the mix is, after looking elsewhere in its text.
    Follow,
    /// Goes on as the file of the mix says, once that has changed.
    LoadChanges,
    /// Undoes what hands have changed since the mix last had a say in it.
    ResetMix,
    /// Beside the library, or the text of a mix.
    Scrollbar,
    /// The side of a pane.
    Edge(Edge),
    /// Chooses what the list at the bottom is of.
    Tab(Tab),
    /// Opens the list of places a bus can play.
    Output(Bus),
    /// In the menu that is open, counted from its top.
    MenuItem(usize),
    /// A library row, counted from the top of the list.
    Row(usize),
    /// A row in the list of mixes, counted from its top.
    Mix(usize),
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
    /// Makes the loop half as long, or the next one if there is none.
    LoopHalve,
    LoopDouble,
    /// Higher or lower, at the same speed.
    Key,
}

impl DeckControl {
    pub const ALL: [Self; 20] = [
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
        Self::LoopHalve,
        Self::LoopDouble,
        Self::Key,
    ];
}

const TEMPO_SLIDER: RangeInclusive<f64> = 0.9..=1.1;

fn to_fraction(value: f64, range: &RangeInclusive<f64>) -> f32 {
    ((value - range.start()) / (range.end() - range.start())).clamp(0.0, 1.0) as f32
}

fn from_fraction(fraction: f32, range: &RangeInclusive<f64>) -> f64 {
    range.start() + f64::from(fraction) * (range.end() - range.start())
}

fn percent(value: f32) -> String {
    format!("{:.0}%", value * 100.0)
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
                Self::HeadphoneMix,
                Self::HeadphoneVolume,
                Self::PlayAll,
                Self::EjectMix,
                Self::EjectTab,
                Self::PlayMix,
                Self::EditMix,
                Self::Follow,
                Self::LoadChanges,
                Self::ResetMix,
                Self::Scrollbar,
                Self::Output(Bus::Main),
                Self::Output(Bus::Headphones),
            ])
            .chain(Edge::ALL.map(Self::Edge))
            .chain(Tab::ALL.map(Self::Tab))
    }

    /// Whether it is a row or a tab, which can have buttons on it while it is pointed at.
    pub(crate) fn has_buttons(self) -> bool {
        matches!(self, Self::Row(_) | Self::Mix(_) | Self::Tab(_))
    }

    /// What it is, for whoever points at it or has it read out.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Crossfader => "Crossfader",
            Self::HeadphoneMix => "Phones: up for what the room hears",
            Self::HeadphoneVolume => "Volume",
            Self::PlayAll => "Play or pause everything",
            Self::EjectMix | Self::EjectTab => "Eject Mix",
            Self::PlayMix => "Play",
            Self::EditMix => "Edit",
            Self::Follow => "Scroll to Now",
            Self::LoadChanges => "Load Changes",
            Self::ResetMix => "Reset to Mix",
            Self::Scrollbar => "Scroll",
            Self::Edge(_) => "Drag to resize; double click to put back",
            Self::Output(Bus::Main) => "Speakers",
            Self::Output(Bus::Headphones) => "Headphones",
            Self::MenuItem(_) => "Menu Item",
            Self::Tab(tab) => tab.title(),
            Self::Row(_) => "Track",
            Self::Mix(_) => "Mix",
            Self::Line(_) => "Line",
            Self::Deck(id, control) => match control {
                DeckControl::Panel => "Deck",
                DeckControl::Waveform => "Waveform",
                DeckControl::Load => ["Load A", "Load B"][id as usize],
                DeckControl::Play => "Play or pause",
                DeckControl::Cue => "Cue",
                DeckControl::Sync => "Sync to the other deck",
                DeckControl::Monitor => "Hear in the headphones",
                DeckControl::Overview => "Place in the track",
                DeckControl::Tempo => "Tempo",
                DeckControl::Trim => "Trim",
                DeckControl::Eq(Band::Low) => "Low",
                DeckControl::Eq(Band::Mid) => "Mid",
                DeckControl::Eq(Band::High) => "High",
                DeckControl::Filter => "Filter",
                DeckControl::Echo => "Echo",
                DeckControl::Fader => "Fader",
                DeckControl::Loop => "Loop",
                DeckControl::LoopHalve => "Halve the loop",
                DeckControl::LoopDouble => "Double the loop",
                DeckControl::Key => "Key",
            },
        }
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

    /// From where a slider is at 0 to where it is at 1, in its own unit.
    fn range(self) -> Option<RangeInclusive<f64>> {
        let control = match self {
            Self::Crossfader => return Some(widen(range::CROSSFADER)),
            Self::HeadphoneMix => return Some(widen(range::HEADPHONE_MIX)),
            Self::HeadphoneVolume => return Some(widen(range::HEADPHONE_VOLUME)),
            Self::Deck(_, control) => control,
            _ => return None,
        };
        Some(match control {
            DeckControl::Tempo => TEMPO_SLIDER,
            DeckControl::Trim => widen(range::TRIM_DB),
            DeckControl::Eq(_) => widen(range::EQ_DB),
            DeckControl::Filter => widen(range::FILTER),
            DeckControl::Echo => widen(range::ECHO),
            DeckControl::Fader => widen(range::FADER),
            DeckControl::Key => range::KEY,
            _ => return None,
        })
    }

    /// Where a slider sits, from 0 (left or bottom) to 1. `None` for controls that are pressed.
    pub fn fraction(self, state: &Snapshot) -> Option<f32> {
        let (id, control) = match self {
            Self::Crossfader => return Some(state.crossfader),
            Self::HeadphoneMix => return Some(state.headphone_mix),
            Self::HeadphoneVolume => return Some(state.headphone_volume),
            Self::Deck(id, control) => (id, control),
            _ => return None,
        };
        let deck = state.deck(id);
        let value = match control {
            DeckControl::Overview => {
                return Some(to_fraction(deck.position, &(0.0..=deck.duration.max(1e-9))));
            }
            DeckControl::Tempo => deck.tempo,
            DeckControl::Trim => deck.trim_db.into(),
            DeckControl::Eq(band) => deck.eq_db[band as usize].into(),
            DeckControl::Filter => deck.filter.into(),
            DeckControl::Echo => deck.echo.into(),
            DeckControl::Fader => deck.fader.into(),
            DeckControl::Key => deck.key,
            _ => return None,
        };
        Some(to_fraction(value, &self.range()?))
    }

    /// Moves a slider to `fraction`.
    pub fn slide(self, fraction: f32, pace: Pace) -> Option<Command> {
        let value = fraction.clamp(0.0, 1.0);
        match self {
            Self::HeadphoneMix => Some(Command::HeadphoneMix(value, pace)),
            Self::HeadphoneVolume => Some(Command::HeadphoneVolume(value, pace)),
            _ => self.step(value, pace)?.command(),
        }
    }

    /// The same as part of a mix, which has no say in the headphones. The key only goes in steps, at
    /// once.
    pub fn step(self, fraction: f32, pace: Pace) -> Option<Step> {
        let value = from_fraction(fraction.clamp(0.0, 1.0), &self.range()?);
        let (id, control) = match self {
            Self::Crossfader => return Some(Step::Crossfader(value as f32, pace)),
            Self::Deck(id, control) => (id, control),
            _ => return None,
        };
        let command = match control {
            DeckControl::Tempo => DeckCommand::Tempo(value, pace),
            DeckControl::Trim => DeckCommand::TrimDb(value as f32, pace),
            DeckControl::Eq(band) => DeckCommand::EqDb(band, value as f32, pace),
            DeckControl::Filter => DeckCommand::Filter(value as f32, pace),
            DeckControl::Echo => DeckCommand::Echo(value as f32, pace),
            DeckControl::Fader => DeckCommand::Fader(value as f32, pace),
            DeckControl::Key => DeckCommand::Key(value),
            _ => return None,
        };
        Some(Step::Deck(id, command))
    }

    /// Whether one deck can give this to the other: the same part of the sound, on both.
    pub fn trades_with(self, other: Self) -> bool {
        use DeckControl::{Eq, Fader};
        matches!(
            (self, other),
            (Self::Deck(a, one @ (Eq(_) | Fader)), Self::Deck(b, two)) if a != b && one == two
        )
    }

    /// What a slider is set to, short enough to sit under it.
    pub fn value(self, state: &Snapshot) -> Option<String> {
        let (id, control) = match self {
            Self::Crossfader => {
                let toward_b = state.crossfader * 100.0;
                return Some(format!("A {:.0} · {toward_b:.0} B", 100.0 - toward_b));
            }
            Self::HeadphoneMix => return Some(percent(state.headphone_mix)),
            Self::HeadphoneVolume => return Some(percent(state.headphone_volume)),
            Self::Deck(id, control) => (id, control),
            _ => return None,
        };
        let deck = state.deck(id);
        Some(match control {
            DeckControl::Tempo => format!("{:+.1}%", (deck.tempo - 1.0) * 100.0),
            DeckControl::Trim => format!("{:+.1}", deck.trim_db),
            DeckControl::Eq(band) => format!("{:+.1}", deck.eq_db[band as usize]),
            DeckControl::Filter => format!("{:+.0}%", deck.filter * 100.0),
            DeckControl::Echo => percent(deck.echo),
            DeckControl::Fader => percent(deck.fader),
            DeckControl::Key => format!("{:+.0}", deck.key),
            _ => return None,
        })
    }

    pub fn is_horizontal(self) -> bool {
        matches!(
            self,
            Self::Crossfader | Self::HeadphoneVolume | Self::Deck(_, DeckControl::Overview)
        )
    }
}
