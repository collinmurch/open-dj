//! How slider values are written, in mixes and scripts.

use super::{Control, DeckControl};
use engine::range;
use language::Scale;
use std::ops::RangeInclusive;

const fn times(range: RangeInclusive<f32>, times: f64) -> RangeInclusive<f64> {
    *range.start() as f64 * times..=*range.end() as f64 * times
}

const fn percent(names: &'static [(&'static str, f64)]) -> Scale {
    Scale {
        unit: "%",
        range: 0.0..=100.0,
        is_signed: false,
        decimals: 0,
        names,
    }
}

static TRIM: Scale = Scale {
    unit: "db",
    range: times(range::TRIM_DB, 1.0),
    is_signed: true,
    decimals: 1,
    names: &[],
};
static EQ: Scale = Scale {
    range: times(range::EQ_DB, 1.0),
    names: &[("off", *range::EQ_DB.start() as f64), ("flat", 0.0)],
    ..TRIM
};
static FILTER: Scale = Scale {
    range: times(range::FILTER, 100.0),
    is_signed: true,
    ..percent(&[("center", 0.0)])
};
static ECHO: Scale = percent(&[("off", 0.0)]);
static FADER: Scale = percent(&[("off", 0.0), ("full", 100.0)]);
static CROSSFADER: Scale = percent(&[("a", 0.0), ("center", 50.0), ("b", 100.0)]);
static PLAIN: Scale = percent(&[]);
static KEY: Scale = Scale {
    unit: " semitones",
    range: range::KEY,
    is_signed: true,
    decimals: 0,
    names: &[],
};
/// Relative to the recording.
static TEMPO: Scale = Scale {
    range: -10.0..=10.0,
    is_signed: true,
    decimals: 1,
    ..percent(&[])
};
static EDGE: Scale = Scale {
    unit: "px",
    range: 0.0..=10_000.0,
    is_signed: false,
    decimals: 0,
    names: &[],
};

impl Control {
    /// `None` for controls without a value to go to.
    pub fn scale(self) -> Option<&'static Scale> {
        Some(match self {
            Self::Crossfader => &CROSSFADER,
            Self::HeadphoneMix | Self::HeadphoneVolume => &PLAIN,
            Self::Edge(_) => &EDGE,
            Self::Deck(_, control) => match control {
                DeckControl::Tempo => &TEMPO,
                DeckControl::Trim => &TRIM,
                DeckControl::Eq(_) => &EQ,
                DeckControl::Filter => &FILTER,
                DeckControl::Echo => &ECHO,
                DeckControl::Fader => &FADER,
                DeckControl::Key => &KEY,
                DeckControl::Overview => &PLAIN,
                _ => return None,
            },
            _ => return None,
        })
    }

    /// Where a double click or double tap returns a slider, and where a mix starts it, in its
    /// written unit.
    pub fn rest(self) -> Option<f64> {
        match self {
            Self::Crossfader => Some(50.0),
            Self::HeadphoneVolume | Self::Deck(_, DeckControl::Fader) => Some(100.0),
            Self::HeadphoneMix
            | Self::Deck(
                _,
                DeckControl::Tempo
                | DeckControl::Trim
                | DeckControl::Eq(_)
                | DeckControl::Filter
                | DeckControl::Echo
                | DeckControl::Key,
            ) => Some(0.0),
            _ => None,
        }
    }

    pub fn resting_fraction(self) -> Option<f32> {
        Some(self.scale()?.fraction(self.rest()?) as f32)
    }

    /// Where a flip sends a slider that is not there already: silent, or for an echo, ringing.
    pub fn away(self) -> Option<f64> {
        match self {
            Self::Deck(_, DeckControl::Eq(_)) => Some((*range::EQ_DB.start()).into()),
            Self::Deck(_, DeckControl::Fader) => Some(0.0),
            Self::Deck(_, DeckControl::Echo) => Some(70.0),
            _ => None,
        }
    }

    pub fn away_fraction(self) -> Option<f32> {
        Some(self.scale()?.fraction(self.away()?) as f32)
    }
}
