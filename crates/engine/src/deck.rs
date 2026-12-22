use crate::{
    DeckCommand, DeckSnapshot, Frame, Track,
    dsp::{Eq, Smooth, db_to_gain},
    range,
};
use alloc::sync::Arc;

const DECLICK_SECONDS: f64 = 0.004;

/// What a deck was playing before a discontinuity, fading out under what replaced it.
#[derive(Debug)]
struct Ghost {
    track: Arc<Track>,
    position: f64,
    rate: f64,
}

#[derive(Debug)]
pub struct Deck {
    pub track: Option<Arc<Track>>,
    /// Playhead in source frames. Negative before the track starts.
    pub position: f64,
    pub playing: bool,
    pub tempo: f64,
    pub nudge: f64,
    cue: f64,
    output_rate: f64,
    ghost: Option<Ghost>,
    fade: f64,
    trim_db: f32,
    trim: Smooth,
    eq: Eq,
    fader: f32,
    level: Smooth,
    monitor: Smooth,
    peak: f32,
}

impl Deck {
    pub fn new(output_rate: f64) -> Self {
        Self {
            track: None,
            position: 0.0,
            playing: false,
            tempo: 1.0,
            nudge: 0.0,
            cue: 0.0,
            output_rate,
            ghost: None,
            fade: 1.0,
            trim_db: 0.0,
            trim: Smooth::new(1.0),
            eq: Eq::new(output_rate),
            fader: 1.0,
            level: Smooth::new(1.0),
            monitor: Smooth::new(0.0),
            peak: 0.0,
        }
    }

    pub fn apply(&mut self, command: DeckCommand) {
        match command {
            DeckCommand::Load(track) => {
                self.leave_ghost();
                self.track = Some(track);
                self.position = 0.0;
                self.cue = 0.0;
                self.tempo = 1.0;
                self.playing = false;
            }
            DeckCommand::TogglePlay => {
                let Some(track) = &self.track else { return };
                if self.playing {
                    self.leave_ghost();
                } else if self.position >= track.len() {
                    self.position = 0.0;
                }
                self.playing = !self.playing;
                self.fade = 0.0;
            }
            DeckCommand::Cue if self.playing => {
                self.jump(self.cue);
                self.playing = false;
            }
            DeckCommand::Cue => self.cue = self.position,
            DeckCommand::SeekSeconds(seconds) => {
                if let Some(track) = &self.track {
                    let target = (seconds * track.sample_rate).clamp(0.0, track.len());
                    self.jump(target);
                }
            }
            DeckCommand::JumpBeats(beats) => {
                if let Some(track) = &self.track
                    && let Some(grid) = &track.grid
                {
                    let target = grid.frame_at(grid.beat_at(self.position) + beats);
                    let target = target.clamp(0.0, track.len());
                    self.jump(target);
                }
            }
            DeckCommand::Tempo(tempo) => {
                self.tempo = tempo.clamp(*range::TEMPO.start(), *range::TEMPO.end());
            }
            DeckCommand::Nudge(nudge) => self.nudge = nudge.clamp(-0.5, 0.5),
            DeckCommand::ToggleMonitor => self.monitor.target = 1.0 - self.monitor.target,
            DeckCommand::TrimDb(db) => {
                self.trim_db = db.clamp(*range::TRIM_DB.start(), *range::TRIM_DB.end());
                self.trim.target = db_to_gain(self.trim_db);
            }
            DeckCommand::EqDb(band, db) => self.eq.set(band, db),
            DeckCommand::Fader(level) => self.fader = level.clamp(0.0, 1.0),
            DeckCommand::ToggleSync => {}
        }
    }

    pub fn jump(&mut self, position: f64) {
        self.leave_ghost();
        self.position = position;
    }

    fn leave_ghost(&mut self) {
        let rate = self.source_frames(1) * self.tempo;
        self.ghost = match &self.track {
            Some(track) if self.playing => Some(Ghost {
                track: track.clone(),
                position: self.position,
                rate,
            }),
            _ => None,
        };
        self.fade = 0.0;
    }

    /// Source frames per `count` output frames at normal speed.
    pub fn source_frames(&self, count: usize) -> f64 {
        self.track.as_ref().map_or(0.0, |track| {
            track.sample_rate / self.output_rate * count as f64
        })
    }

    pub fn beat(&self) -> Option<f64> {
        let grid = self.track.as_ref()?.grid.as_ref()?;
        Some(grid.beat_at(self.position))
    }

    /// Mixes one chunk into the buses while the playhead moves to `end`.
    pub fn render(&mut self, end: f64, crossfade: f32, main: &mut [Frame], cue: &mut [Frame]) {
        let frames = main.len();
        let per_frame = Smooth::coefficient(self.output_rate, 1);
        self.eq.glide(Smooth::coefficient(self.output_rate, frames));
        self.level.target = self.fader * crossfade;

        let start = self.position;
        let step = (end - start) / frames as f64;
        let fade_step = 1.0 / (DECLICK_SECONDS * self.output_rate);
        let mut peak = 0.0f32;

        for (index, (main, cue)) in main.iter_mut().zip(cue).enumerate() {
            let mut frame = Frame::default();
            if self.playing
                && let Some(track) = &self.track
            {
                let gain = self.fade as f32;
                frame = track
                    .sample(start + step * index as f64)
                    .map(|sample| sample * gain);
            }
            if let Some(ghost) = &mut self.ghost {
                let gain = 1.0 - self.fade as f32;
                let old = ghost.track.sample(ghost.position);
                frame = core::array::from_fn(|ch| frame[ch] + old[ch] * gain);
                ghost.position += ghost.rate;
            }
            self.fade = (self.fade + fade_step).min(1.0);

            let trim = self.trim.step(per_frame);
            let level = self.level.step(per_frame);
            let monitor = self.monitor.step(per_frame);
            let channel = self.eq.run(frame.map(|sample| sample * trim));
            for ch in 0..2 {
                main[ch] += channel[ch] * level;
                cue[ch] += channel[ch] * monitor;
                peak = peak.max((channel[ch] * level).abs());
            }
        }

        if self.fade >= 1.0 {
            self.ghost = None;
        }
        let release = libm::expf(-(frames as f32) / (0.3 * self.output_rate as f32));
        self.peak = peak.max(self.peak * release);
        self.position = end;
        if let Some(track) = &self.track
            && self.playing
            && end >= track.len()
        {
            self.position = track.len();
            self.playing = false;
        }
    }

    pub fn snapshot(&self, synced: bool) -> DeckSnapshot {
        let rate = self.track.as_ref().map_or(1.0, |track| track.sample_rate);
        let grid = self.track.as_ref().and_then(|track| track.grid.as_ref());
        DeckSnapshot {
            track: self.track.as_ref().map(|track| track.id),
            playing: self.playing,
            synced,
            position: self.position / rate,
            duration: self.track.as_ref().map_or(0.0, |track| track.len() / rate),
            cue: self.cue / rate,
            tempo: self.tempo,
            nudge: self.nudge,
            bpm: grid.map(|grid| grid.bpm(rate) * self.tempo),
            beat: self.beat(),
            monitor: self.monitor.target > 0.5,
            trim_db: self.trim_db,
            eq_db: self.eq.targets(),
            fader: self.fader,
            peak: self.peak,
        }
    }
}
