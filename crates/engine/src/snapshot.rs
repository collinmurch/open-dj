use crate::{CueAction, DeckId, TrackId};

/// Everything an interface may know about the engine. Times are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    pub decks: [DeckSnapshot; 2],
    pub crossfader: f32,
    pub headphone_mix: f32,
    pub headphone_volume: f32,
    /// A control is still easing.
    pub easing: bool,
    /// Hands have changed something from how the score has it.
    pub strays: bool,
    /// The score waits for `Resume`.
    pub paused: bool,
    /// Beat length of the score, on the deck that sets the tempo.
    pub beat: f64,
    /// Output frames rendered since the engine started.
    pub frames: u64,
    /// Commands applied since the engine started.
    pub commands: u64,
    pub performed: u64,
    /// Seconds since the last moment that the score waited for.
    pub waited: f64,
    pub to_perform: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckSnapshot {
    pub track: Option<TrackId>,
    /// A hand replaced the score's track, so steps for this deck are skipped.
    pub replaced: bool,
    pub playing: bool,
    /// Stopped by `Pause`, and restarts on `Resume`.
    pub resumes: bool,
    pub synced: bool,
    /// Held by the user, and moving only as they move it.
    pub held: bool,
    pub position: f64,
    pub duration: f64,
    pub cue: f64,
    pub cue_action: CueAction,
    /// Playing only while the cue button is held.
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

    /// This state `seconds` later, for drawing between audio blocks.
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
