use engine::{
    BeatGrid, Command, DeckCommand, DeckId, Engine, Frame, Output, Snapshot, Step, Timeline, Track,
    TrackId,
};
use std::sync::Arc;

pub fn track(rate: f64, seconds: f64, beats: Vec<f64>, wave: impl Fn(f64) -> Frame) -> Arc<Track> {
    let frames = (0..(rate * seconds) as usize)
        .map(|index| wave(index as f64 / rate))
        .collect::<Vec<_>>();
    let grid = BeatGrid::new(beats.iter().map(|beat| beat * rate).collect::<Vec<_>>());
    Arc::new(Track::new(TrackId(1), rate, frames, grid))
}

pub fn steady(bpm: f64, first: f64, seconds: f64) -> Vec<f64> {
    (0..)
        .map(|beat| first + f64::from(beat) * 60.0 / bpm)
        .take_while(|&time| time < seconds)
        .collect()
}

pub fn tone(time: f64) -> Frame {
    [(time * 220.0 * std::f64::consts::TAU).sin() as f32 * 0.5; 2]
}

pub struct Rig {
    pub engine: Engine,
    pub rate: f64,
}

impl Rig {
    pub fn new(rate: f64) -> Self {
        Self {
            engine: Engine::new(rate),
            rate,
        }
    }

    pub fn send(&mut self, deck: DeckId, commands: impl IntoIterator<Item = DeckCommand>) {
        let commands = commands
            .into_iter()
            .map(|command| Command::Deck(deck, command));
        self.set(commands);
    }

    pub fn set(&mut self, commands: impl IntoIterator<Item = Command>) {
        let output = Output {
            main: &mut [],
            cue: &mut [],
        };
        self.engine.render(commands, output);
    }

    pub fn run(&mut self, seconds: f64) -> (Vec<Frame>, Vec<Frame>) {
        let frames = (seconds * self.rate).round() as usize;
        let (mut main, mut cue) = (
            vec![Frame::default(); frames],
            vec![Frame::default(); frames],
        );
        for (main, cue) in main.chunks_mut(512).zip(cue.chunks_mut(512)) {
            self.engine.render([], Output { main, cue });
        }
        (main, cue)
    }
}

/// An engine `lead` seconds before the first `count` of `steps` are done.
pub fn rehearse(rate: f64, steps: &[Step], count: usize, lead: f64) -> Option<Engine> {
    let timeline = Timeline::new(rate, steps);
    let way = timeline.way(count, lead)?;
    Some(timeline.go(&way, steps))
}

pub fn peak(frames: &[Frame]) -> f32 {
    frames
        .iter()
        .flatten()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

/// The snapshot, without what depends on how long an engine has been running.
pub fn place(rig: &Rig) -> Snapshot {
    let mut snapshot = rig.engine.snapshot();
    (snapshot.frames, snapshot.commands) = (0, 0);
    for deck in &mut snapshot.decks {
        deck.peak = 0.0;
    }
    snapshot
}
