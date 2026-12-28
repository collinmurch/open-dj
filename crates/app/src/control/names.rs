//! What scripts call each control.

use super::{Bus, Control, DeckControl};
use engine::{Band, DeckId};
use std::{fmt, str::FromStr};

impl DeckControl {
    /// By itself, or after a song's name.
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
            Self::LoopHalve => "shorter loop",
            Self::LoopDouble => "longer loop",
            Self::Key => "key",
        }
    }
}

impl fmt::Display for Control {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Deck(id, control) => {
                let deck = ["deck a", "deck b"][*id as usize];
                return match control {
                    DeckControl::Panel => formatter.write_str(deck),
                    _ => write!(formatter, "{} on {deck}", control.name()),
                };
            }
            Self::MenuItem(index) => return write!(formatter, "menu item {index}"),
            Self::Row(index) => return write!(formatter, "track {index}"),
            Self::Mix(index) => return write!(formatter, "mix {index}"),
            Self::Line(number) => return write!(formatter, "line {number}"),
            Self::Crossfader => "crossfader",
            Self::HeadphoneMix => "headphone mix",
            Self::HeadphoneVolume => "headphone volume",
            Self::PlayAll => "play everything",
            Self::EjectMix => "eject mix",
            Self::EjectTab => "eject tab",
            Self::PlayMix => "play mix",
            Self::EditMix => "edit mix",
            Self::Follow => "scroll to now",
            Self::LoadChanges => "load changes",
            Self::ResetMix => "reset to mix",
            Self::Scrollbar => "scrollbar",
            Self::Edge(edge) => edge.name(),
            Self::Tab(tab) => tab.name(),
            Self::Output(Bus::Main) => "main output",
            Self::Output(Bus::Headphones) => "headphone output",
        };
        formatter.write_str(name)
    }
}

impl FromStr for Control {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> anyhow::Result<Self> {
        if let Some((list, number)) = name.rsplit_once(' ')
            && let Ok(number) = number.parse()
        {
            match list {
                "track" => return Ok(Self::Row(number)),
                "mix" => return Ok(Self::Mix(number)),
                "line" => return Ok(Self::Line(number)),
                "menu item" => return Ok(Self::MenuItem(number)),
                _ => {}
            }
        }
        Self::all()
            .find(|control| control.to_string() == name)
            .ok_or_else(|| anyhow::anyhow!("there is no control called {name}"))
    }
}

impl Control {
    /// Controls that there can be any number of, where `N` is which.
    pub const NUMBERED: [&str; 4] = ["track N", "mix N", "line N", "menu item N"];

    pub(crate) fn on(deck: DeckId, name: &str) -> Option<Self> {
        let mut controls = DeckControl::ALL.into_iter();
        let control = controls.find(|control| control.name() == name)?;
        Some(Self::Deck(deck, control))
    }
}
