use crate::{CueAction, DeckId, TrackId, sync::octave};

/// Everything a user interface may know about the engine. Times are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    pub decks: [DeckSnapshot; 2],
    pub crossfader: f32,
    /// A control is still on its way to where it was eased.
    pub easing: bool,
    /// Output frames rendered since the engine started.
    pub frames: u64,
    /// Commands applied since the engine started.
    pub commands: u64,
    /// Steps finished since the score was last dropped.
    pub performed: u64,
    /// Steps of the score still to come.
    pub to_perform: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckSnapshot {
    pub track: Option<TrackId>,
    pub playing: bool,
    pub synced: bool,
    /// In the user's hand, so moving only as they move it.
    pub held: bool,
    pub position: f64,
    pub duration: f64,
    pub cue: f64,
    pub cue_action: CueAction,
    /// Playing only until the cue button is released.
    pub listening: bool,
    pub tempo: f64,
    pub nudge: f64,
    pub bpm: Option<f64>,
    pub beat: Option<f64>,
    pub monitor: bool,
    pub trim_db: f32,
    pub eq_db: [f32; 3],
    /// From -1, only the lowest lows, to 1, only the highest highs.
    pub filter: f32,
    /// How many beats are repeating.
    pub looping: Option<f64>,
    /// The loop is a roll, over which the track goes on unheard.
    pub rolling: bool,
    /// In semitones.
    pub key: f64,
    pub echo: f32,
    pub fader: f32,
    pub peak: f32,
}

impl Snapshot {
    pub fn deck(&self, id: DeckId) -> &DeckSnapshot {
        &self.decks[id as usize]
    }

    /// Deck B's distance from the nearest beat of deck A, in beats of deck B.
    pub fn phase_error(&self) -> Option<f64> {
        let [a, b] = &self.decks;
        let distance = b.beat? - a.beat? * octave(a.bpm?, b.bpm?);
        Some(distance - libm::round(distance))
    }

    /// The same moment `seconds` later, for drawing between audio blocks.
    pub fn after(mut self, seconds: f64) -> Self {
        let moving = |deck: &&mut DeckSnapshot| deck.playing && !deck.held;
        for deck in self.decks.iter_mut().filter(moving) {
            let speed = deck.tempo * (1.0 + deck.nudge);
            deck.position = (deck.position + seconds * speed).min(deck.duration);
            deck.beat = deck
                .beat
                .zip(deck.bpm)
                .map(|(beat, bpm)| beat + seconds * bpm * (1.0 + deck.nudge) / 60.0);
        }
        self
    }
}
