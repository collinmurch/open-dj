//! The mixing engine.
//!
//! `no_std`, so that files, threads, locks and clocks, which could stall an audio callback, do not
//! compile.
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod channel;
mod command;
mod deck;
mod dsp;
mod headphones;
mod mixer;
mod score;
mod snapshot;
mod sync;
mod tempo;
mod timeline;
mod track;

pub use command::{Band, Command, CueAction, DeckCommand, DeckId, Moment, Pace, Step};
pub use dsp::db_to_gain;
pub use mixer::{Engine, Output};
pub use snapshot::{DeckSnapshot, LoopSnapshot, Snapshot};
pub use timeline::{Timeline, Way};
pub use track::{BeatGrid, Track, TrackId, interpolate};

pub type Frame = [f32; 2];

pub mod range {
    use core::ops::RangeInclusive;

    pub const CROSSFADER: RangeInclusive<f32> = 0.0..=1.0;
    pub const FADER: RangeInclusive<f32> = 0.0..=1.0;
    /// 0 is only the monitored decks, 1 is only what the room hears.
    pub const HEADPHONE_MIX: RangeInclusive<f32> = 0.0..=1.0;
    pub const HEADPHONE_VOLUME: RangeInclusive<f32> = 0.0..=1.0;
    pub const EQ_DB: RangeInclusive<f32> = -26.0..=6.0;
    pub const TRIM_DB: RangeInclusive<f32> = -12.0..=12.0;
    pub const FILTER: RangeInclusive<f32> = -1.0..=1.0;
    pub const ECHO: RangeInclusive<f32> = 0.0..=1.0;
    /// In semitones.
    pub const KEY: RangeInclusive<f64> = -12.0..=12.0;
    pub const TEMPO: RangeInclusive<f64> = 0.5..=2.0;
    /// In beats.
    pub const LOOP: RangeInclusive<f64> = 0.03125..=64.0;
}
