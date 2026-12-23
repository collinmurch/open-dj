use crate::{
    BeatGrid, CueAction, DeckCommand, DeckSnapshot, Frame, Track,
    dsp::{Dial, EASE_SECONDS, Eq, Smooth, db_to_gain},
    range,
};
use alloc::sync::Arc;

/// How soon a bend is over, and the most it changes the speed.
const BEND_SECONDS: f64 = 0.08;
const STEEPEST_BEND: f64 = 0.08;
/// How far tempo eases in `EASE_SECONDS`: from one end of its slider to the other.
const TEMPO_EASE: f64 = 0.2;
const DECLICK_SECONDS: f64 = 0.004;
/// How closely a held track follows the hand: smooth between screen frames, but not sluggish.
const HAND_SECONDS: f64 = 0.015;

/// What a deck was playing before a discontinuity, fading out under what replaced it.
#[derive(Debug)]
struct Ghost {
    track: Arc<Track>,
    position: f64,
    step: f64,
    gain: f32,
}

#[derive(Debug)]
pub struct Deck {
    pub track: Option<Arc<Track>>,
    /// Playhead in source frames. Negative before the track starts.
    pub position: f64,
    pub playing: bool,
    pub tempo: f64,
    tempo_goal: Option<f64>,
    /// Seconds still to be made up by bending.
    bend: f64,
    /// The change of speed that is making them up.
    pub nudge: f64,
    /// Where the user's hand wants the playhead, while they hold the track.
    held: Option<f64>,
    /// Silences a held track as it comes to rest, as a stopped record is silent.
    motion: Smooth,
    /// Source frames per output frame, most recently.
    step: f64,
    cue: f64,
    /// Playing only until the cue button is released.
    pub listening: bool,
    output_rate: f64,
    ghost: Option<Ghost>,
    fade: f64,
    trim_db: Dial,
    trim: Smooth,
    eq: Eq,
    fader: Dial,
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
            tempo_goal: None,
            bend: 0.0,
            nudge: 0.0,
            held: None,
            motion: Smooth::new(1.0),
            step: 0.0,
            cue: 0.0,
            listening: false,
            output_rate,
            ghost: None,
            fade: 1.0,
            trim_db: Dial::new(0.0),
            trim: Smooth::new(1.0),
            eq: Eq::new(output_rate),
            fader: Dial::new(1.0),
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
                self.tempo_goal = None;
                self.playing = false;
                self.listening = false;
                self.held = None;
                self.motion.set(1.0);
            }
            DeckCommand::TogglePlay if self.listening => self.listening = false,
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
            DeckCommand::Cue => match self.cue_action() {
                CueAction::Return => self.return_to_cue(),
                CueAction::Listen => {
                    self.playing = self.track.is_some();
                    self.listening = self.playing;
                    self.fade = 0.0;
                }
                CueAction::Set => self.cue = self.position,
            },
            DeckCommand::ReleaseCue if self.listening => self.return_to_cue(),
            DeckCommand::ReleaseCue => {}
            DeckCommand::SeekSeconds(seconds) => {
                if let Some(track) = &self.track {
                    let target = (seconds * track.sample_rate).clamp(0.0, track.len());
                    self.jump(target);
                }
            }
            DeckCommand::Grab => {
                if self.track.is_some() && self.held.is_none() {
                    self.held = Some(self.position);
                    if !self.playing {
                        self.motion.set(0.0);
                    }
                }
            }
            DeckCommand::Drag(seconds) => {
                if let (Some(track), Some(target)) = (&self.track, &mut self.held) {
                    *target = (*target + seconds * track.sample_rate).clamp(0.0, track.len());
                }
            }
            DeckCommand::Release => {
                if let Some(target) = self.held.take() {
                    self.jump(target);
                    self.motion.set(1.0);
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
                self.tempo_goal = None;
            }
            DeckCommand::EaseTempo(tempo) => {
                self.tempo_goal = Some(tempo.clamp(*range::TEMPO.start(), *range::TEMPO.end()));
            }
            DeckCommand::Bend(seconds) => {
                let most = STEEPEST_BEND * BEND_SECONDS;
                self.bend = (self.bend + seconds).clamp(-most, most);
            }
            DeckCommand::ToggleMonitor => self.monitor.target = 1.0 - self.monitor.target,
            DeckCommand::TrimDb(db) => {
                self.trim_db
                    .set(db.clamp(*range::TRIM_DB.start(), *range::TRIM_DB.end()));
            }
            DeckCommand::EaseTrimDb(db) => {
                self.trim_db
                    .ease(db.clamp(*range::TRIM_DB.start(), *range::TRIM_DB.end()));
            }
            DeckCommand::EqDb(band, db) => self.eq.set(band, db),
            DeckCommand::EaseEqDb(band, db) => self.eq.ease(band, db),
            DeckCommand::Fader(level) => self.fader.set(level.clamp(0.0, 1.0)),
            DeckCommand::EaseFader(level) => self.fader.ease(level.clamp(0.0, 1.0)),
            // Sync sets the tempo from here on.
            DeckCommand::ToggleSync => self.tempo_goal = None,
        }
    }

    fn cue_action(&self) -> CueAction {
        let ended = self
            .track
            .as_ref()
            .is_some_and(|track| self.position >= track.len());
        if self.playing || ended {
            CueAction::Return
        } else if (self.position - self.cue).abs() < 1.0 {
            CueAction::Listen
        } else {
            CueAction::Set
        }
    }

    fn return_to_cue(&mut self) {
        self.jump(self.cue);
        self.playing = false;
        self.listening = false;
    }

    pub fn jump(&mut self, position: f64) {
        self.leave_ghost();
        self.position = position;
        self.held = self.held.map(|_| position);
    }

    fn leave_ghost(&mut self) {
        self.ghost = match &self.track {
            Some(track) if self.is_sounding() => Some(Ghost {
                track: track.clone(),
                position: self.position,
                step: self.step,
                gain: self.fade as f32 * self.motion.current(),
            }),
            _ => None,
        };
        self.fade = 0.0;
    }

    pub fn set_output_rate(&mut self, output_rate: f64) {
        self.output_rate = output_rate;
        self.eq.set_sample_rate(output_rate);
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn is_easing(&self) -> bool {
        self.eq.is_easing()
            || self.trim_db.is_easing()
            || self.fader.is_easing()
            || self.tempo_goal.is_some()
    }

    fn is_sounding(&self) -> bool {
        self.playing || self.is_held()
    }

    /// Sets the speed change for the next `count` output frames. Call once for each chunk.
    pub fn bend(&mut self, count: usize) {
        const DONE: f64 = 1e-7;
        if !self.playing || self.bend.abs() < DONE {
            self.bend = 0.0;
        }
        self.nudge = self.bend / BEND_SECONDS;
        self.bend -= self.nudge * count as f64 / self.output_rate;
    }

    /// Where the playhead will be after `count` output frames, left to itself.
    pub fn position_after(&self, count: usize) -> f64 {
        if let Some(target) = self.held {
            let reach = 1.0 - libm::exp(-(count as f64) / (HAND_SECONDS * self.output_rate));
            self.position + (target - self.position) * reach
        } else if self.playing {
            self.position + self.source_frames(count) * self.tempo * (1.0 + self.nudge)
        } else {
            self.position
        }
    }

    /// Source frames per `count` output frames at normal speed.
    pub fn source_frames(&self, count: usize) -> f64 {
        self.track.as_ref().map_or(0.0, |track| {
            track.sample_rate / self.output_rate * count as f64
        })
    }

    pub fn grid(&self) -> Option<&BeatGrid> {
        self.track.as_ref()?.grid.as_ref()
    }

    /// Beats per minute at normal speed.
    pub fn native_bpm(&self) -> Option<f64> {
        let track = self.track.as_ref()?;
        Some(track.grid.as_ref()?.bpm(track.sample_rate))
    }

    pub fn beat(&self) -> Option<f64> {
        Some(self.grid()?.beat_at(self.position))
    }

    /// Mixes one chunk into the buses while the playhead moves to `end`.
    pub fn render(&mut self, end: f64, crossfade: f32, main: &mut [Frame], cue: &mut [Frame]) {
        let frames = main.len();
        let per_frame = Smooth::coefficient(self.output_rate, 1);
        let seconds = frames as f64 / self.output_rate;
        self.eq.glide(frames);
        self.trim_db.advance(seconds, range::TRIM_DB);
        self.trim.target = db_to_gain(self.trim_db.value);
        self.fader.advance(seconds, 0.0..=1.0);
        if let Some(goal) = self.tempo_goal {
            let step = TEMPO_EASE * seconds / EASE_SECONDS;
            self.tempo += (goal - self.tempo).clamp(-step, step);
            self.tempo_goal.take_if(|goal| *goal == self.tempo);
        }
        self.level.target = self.fader.value * crossfade;

        let start = self.position;
        let step = (end - start) / frames as f64;
        self.step = step;
        if self.is_held() {
            let speed = step.abs() / self.source_frames(1);
            self.motion.target = (4.0 * speed).min(1.0) as f32;
        }
        let sounding = self.is_sounding();
        let fade_step = 1.0 / (DECLICK_SECONDS * self.output_rate);
        let mut peak = 0.0f32;

        for (index, (main, cue)) in main.iter_mut().zip(cue).enumerate() {
            let mut frame = Frame::default();
            let motion = self.motion.step(per_frame);
            if sounding && let Some(track) = &self.track {
                let gain = self.fade as f32 * motion;
                frame = track
                    .sample(start + step * index as f64)
                    .map(|sample| sample * gain);
            }
            if let Some(ghost) = &mut self.ghost {
                let gain = ghost.gain * (1.0 - self.fade as f32);
                let old = ghost.track.sample(ghost.position);
                frame = core::array::from_fn(|ch| frame[ch] + old[ch] * gain);
                ghost.position += ghost.step;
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
            && self.held.is_none()
            && end >= track.len()
        {
            self.position = track.len();
            self.playing = false;
        }
    }

    pub fn snapshot(&self, synced: bool) -> DeckSnapshot {
        let rate = self.track.as_ref().map_or(1.0, |track| track.sample_rate);
        DeckSnapshot {
            track: self.track.as_ref().map(|track| track.id),
            playing: self.playing,
            synced,
            held: self.is_held(),
            position: self.position / rate,
            duration: self.track.as_ref().map_or(0.0, |track| track.len() / rate),
            cue: self.cue / rate,
            cue_action: self.cue_action(),
            listening: self.listening,
            tempo: self.tempo,
            nudge: self.nudge,
            bpm: self.native_bpm().map(|bpm| bpm * self.tempo),
            beat: self.beat(),
            monitor: self.monitor.target > 0.5,
            trim_db: self.trim_db.value,
            eq_db: self.eq.settings(),
            fader: self.fader.value,
            peak: self.peak,
        }
    }
}
