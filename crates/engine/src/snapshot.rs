use crate::{CueAction, DeckId, TrackId};

/// Everything a user interface may know about the engine. Times are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    pub decks: [DeckSnapshot; 2],
    pub crossfader: f32,
    pub headphone_mix: f32,
    pub headphone_volume: f32,
    /// A control is still on its way to where it was eased.
    pub easing: bool,
    /// Hands have made something other than what the score alone would have.
    pub strays: bool,
    /// The score waits for `Resume`.
    pub paused: bool,
    /// How long a beat of the score lasts, on the deck that sets the tempo.
    pub beat: f64,
    /// Output frames rendered since the engine started.
    pub frames: u64,
    /// Commands applied since the engine started.
    pub commands: u64,
    /// Steps of the score finished.
    pub performed: u64,
    /// How many seconds ago the last moment was that the score waited for.
    pub waited: f64,
    /// Steps of the score still to come.
    pub to_perform: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckSnapshot {
    pub track: Option<TrackId>,
    /// It is not the track that the score put there, so that nothing the score says of that one is done.
    pub replaced: bool,
    pub playing: bool,
    /// Stopped by `Pause`, and to play again on `Resume`.
    pub resumes: bool,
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
    pub looping: Option<LoopSnapshot>,
    /// In semitones.
    pub key: f64,
    pub echo: f32,
    pub fader: f32,
    pub peak: f32,
}

/// The stretch of a track that is repeating.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopSnapshot {
    pub start: f64,
    pub end: f64,
    pub beats: f64,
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
            if let Some(looping) = deck.looping.filter(|looping| deck.position >= looping.end) {
                let length = looping.end - looping.start;
                let rounds = libm::floor((deck.position - looping.start) / length);
                deck.position -= rounds * length;
                deck.beat = deck.beat.map(|beat| beat - rounds * looping.beats);
            }
        }
        self
    }
}

/// Follower beats per leader beat, so 87 BPM meets 174 without playing at double speed.
pub fn octave(leader_bpm: f64, follower_bpm: f64) -> f64 {
    libm::exp2(libm::round(libm::log2(follower_bpm / leader_bpm)))
}
