use crate::{DeckId, TrackId};

/// Everything a user interface may know about the engine. Times are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    pub decks: [DeckSnapshot; 2],
    pub crossfader: f32,
    /// Output frames rendered since the engine started.
    pub frames: u64,
    /// Commands applied since the engine started.
    pub commands: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckSnapshot {
    pub track: Option<TrackId>,
    pub playing: bool,
    pub synced: bool,
    pub position: f64,
    pub duration: f64,
    pub cue: f64,
    pub tempo: f64,
    pub nudge: f64,
    pub bpm: Option<f64>,
    pub beat: Option<f64>,
    pub monitor: bool,
    pub trim_db: f32,
    pub eq_db: [f32; 3],
    pub fader: f32,
    pub peak: f32,
}

impl Snapshot {
    pub fn deck(&self, id: DeckId) -> &DeckSnapshot {
        &self.decks[id as usize]
    }

    /// Deck B's distance from the nearest beat of deck A, in beats.
    pub fn phase_error(&self) -> Option<f64> {
        let distance = self.decks[1].beat? - self.decks[0].beat?;
        Some(distance - libm::round(distance))
    }

    /// The same moment `seconds` later, for drawing between audio blocks.
    pub fn after(mut self, seconds: f64) -> Self {
        for deck in self.decks.iter_mut().filter(|deck| deck.playing) {
            deck.position = (deck.position + seconds * deck.tempo).min(deck.duration);
            deck.beat = deck
                .beat
                .zip(deck.bpm)
                .map(|(beat, bpm)| beat + seconds * bpm / 60.0);
        }
        self
    }
}
