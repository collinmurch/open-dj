mod loops;
mod sound;

use crate::{
    BeatGrid, CueAction, DeckCommand, DeckSnapshot, LoopSnapshot, Pace, Track, TrackId,
    channel::Channel, dsp::Smooth, range, snapshot::octave, tempo::Tempo,
};
use alloc::sync::Arc;
use core::mem;
use loops::Loop;
use sound::Ghost;

/// How long a bend lasts, and the most it changes the speed.
const BEND_SECONDS: f64 = 0.08;
const STEEPEST_BEND: f64 = 0.08;
/// Smoothing for a held track: hides the steps between screen frames without feeling sluggish.
const HAND_SECONDS: f64 = 0.015;

#[derive(Clone, Debug)]
pub struct Deck {
    pub track: Option<Arc<Track>>,
    /// Playhead in source frames. Negative before the track starts.
    pub position: f64,
    /// How many source frames the sound is ahead of the playhead. They differ because the key
    /// changes the sound's speed, and the tempo the playhead's.
    drift: f64,
    /// In semitones.
    key: f64,
    pub playing: bool,
    /// Stopped by `pause`, and restarts on `resume`.
    pub resumes: bool,
    /// Closed while paused, to silence anything that outlasts the deck, such as an echo.
    gate: Smooth,
    pub tempo: Tempo,
    looping: Option<Loop>,
    /// Seconds still to be made up by bending.
    bend: f64,
    /// Change of speed from bending.
    pub nudge: f64,
    held: Option<f64>,
    /// Silences a held track at rest, like a stopped record.
    motion: Smooth,
    step: f64,
    cue: f64,
    /// Playing only while the cue button is held.
    pub listening: bool,
    output_rate: f64,
    ghost: Option<Ghost>,
    fade: f64,
    pub channel: Channel,
}

impl Deck {
    pub fn new(output_rate: f64) -> Self {
        Self {
            track: None,
            position: 0.0,
            drift: 0.0,
            key: 0.0,
            playing: false,
            resumes: false,
            gate: Smooth::new(1.0),
            tempo: Tempo::new(),
            looping: None,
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
            channel: Channel::new(output_rate),
        }
    }

    /// `beat` is its length in seconds, for paces given in beats.
    pub fn apply(&mut self, command: DeckCommand, beat: f64) {
        match command {
            DeckCommand::Load(track) => self.load(track),
            DeckCommand::TogglePlay if self.listening => self.listening = false,
            DeckCommand::TogglePlay => self.toggle_play(),
            DeckCommand::Play(playing) => {
                if playing != self.is_playing() {
                    self.apply(DeckCommand::TogglePlay, beat);
                }
            }
            DeckCommand::Cue => match self.cue_action() {
                CueAction::Return => self.return_to_cue(),
                CueAction::Listen => self.listen(),
                CueAction::Set => self.cue = self.position,
            },
            DeckCommand::ReleaseCue if self.listening => self.return_to_cue(),
            DeckCommand::ReleaseCue => {}
            DeckCommand::SeekSeconds(seconds) => {
                if let Some(track) = &self.track {
                    let target = (seconds * track.sample_rate).clamp(0.0, track.len());
                    self.seek(target);
                }
            }
            DeckCommand::SeekBeat(seconds) => {
                if let Some(target) = self.nearest_beat(seconds) {
                    self.seek(target);
                }
            }
            DeckCommand::CueBeat(seconds) => {
                self.apply(DeckCommand::SeekBeat(seconds), beat);
                self.cue = self.position;
            }
            DeckCommand::Loop(None) => self.looping = None,
            DeckCommand::Loop(Some(beats)) => self.start_loop(beats, false),
            DeckCommand::Roll(Some(beats)) => self.start_loop(beats, true),
            // Handled by the mixer, since sync needs the size of the jump.
            DeckCommand::Roll(None) => {}
            DeckCommand::Grab => self.grab(),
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
            DeckCommand::JumpBeats(beats) => self.jump_beats(beats),
            DeckCommand::Tempo(tempo, pace) => self.tempo.go(tempo, pace, beat),
            DeckCommand::Key(semitones) => {
                let semitones = semitones.clamp(*range::KEY.start(), *range::KEY.end());
                self.key = libm::round(semitones);
            }
            DeckCommand::Bend(seconds) => {
                let most = STEEPEST_BEND * BEND_SECONDS;
                self.bend = (self.bend + seconds).clamp(-most, most);
            }
            DeckCommand::ToggleMonitor => self.channel.toggle_monitor(),
            DeckCommand::TrimDb(db, pace) => self.channel.trim_db.go(db, pace.seconds(beat)),
            DeckCommand::EqDb(band, db, pace) => self.channel.eq.go(band, db, pace.seconds(beat)),
            DeckCommand::Fader(level, pace) => self.channel.fader.go(level, pace.seconds(beat)),
            DeckCommand::Filter(amount, pace) => {
                self.channel.filter.dial.go(amount, pace.seconds(beat));
            }
            DeckCommand::Echo(amount, pace) => {
                self.channel.echo.dial.go(amount, pace.seconds(beat));
            }
            // Sync sets the tempo from here.
            DeckCommand::ToggleSync | DeckCommand::Sync(_) => self.tempo.settle(),
        }
    }

    fn load(&mut self, track: Arc<Track>) {
        self.leave_ghost();
        self.track = Some(track);
        self.position = 0.0;
        self.cue = 0.0;
        self.looping = None;
        self.tempo.set(1.0);
        self.key = 0.0;
        self.playing = false;
        self.resumes = false;
        self.listening = false;
        self.held = None;
        self.motion.set(1.0);
    }

    fn toggle_play(&mut self) {
        let Some(track) = &self.track else { return };
        if self.playing {
            self.leave_ghost();
        } else if self.position >= track.len() {
            self.position = 0.0;
        }
        self.playing = !self.playing;
        self.resumes = false;
        self.fade = 0.0;
    }

    fn jump_beats(&mut self, beats: f64) {
        if let Some(track) = &self.track
            && let Some(grid) = &track.grid
        {
            let target = grid.frame_at(grid.beat_at(self.position) + beats);
            self.seek(target.clamp(0.0, track.len()));
        }
    }

    fn grab(&mut self) {
        if self.track.is_none() || self.held.is_some() {
            return;
        }
        if self.drift != 0.0 {
            self.leave_ghost();
        }
        self.looping = None;
        self.held = Some(self.position);
        if !self.playing {
            self.motion.set(0.0);
        }
    }

    /// Plays from the cue point while the button is held.
    fn listen(&mut self) {
        self.playing = self.track.is_some();
        self.listening = self.playing;
        self.fade = 0.0;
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

    pub fn track_id(&self) -> Option<TrackId> {
        self.track.as_ref().map(|track| track.id)
    }

    /// Whether it is audibly the same as `other`, apart from the sliders.
    pub fn is_in_place(&self, other: &Self) -> bool {
        const APART_SECONDS: f64 = 0.01;
        let most = APART_SECONDS * self.source_frames(self.output_rate);
        let plays = |deck: &Self| deck.playing || deck.resumes;
        let is_in_use = self.listening || self.is_held();
        let looping = |deck: &Self| deck.looping.map(|looping| (looping.start, looping.beats));
        !is_in_use
            && self.track_id() == other.track_id()
            && plays(self) == plays(other)
            && looping(self) == looping(other)
            && (self.position - other.position).abs() <= most
            && (self.cue - other.cue).abs() <= most
    }

    pub fn is_set_like(&self, other: &Self) -> bool {
        self.key == other.key && self.channel.is_set_like(&other.channel)
    }

    /// Takes over from `other` where it is, or `waits` there for `resume`.
    pub fn take_place(&mut self, other: &Self, waits: bool) {
        self.leave_ghost();
        self.track = other.track.clone();
        self.position = other.position;
        self.cue = other.cue;
        self.looping = other.looping;
        self.playing = other.playing && !waits;
        self.resumes = other.playing && waits;
        if waits {
            self.gate.target = 0.0;
        }
        self.listening = false;
        self.held = None;
        self.motion.set(1.0);
        (self.bend, self.nudge) = (other.bend, other.nudge);
    }

    /// Copies `other`'s sliders, including moves in progress.
    pub fn put_like(&mut self, other: &Self) {
        self.channel.put_like(&other.channel);
        self.key = other.key;
        self.tempo = other.tempo;
    }

    pub fn settle(&mut self) {
        self.tempo.settle();
        self.channel.settle();
    }

    /// Stops until `resume`, keeping its place.
    pub fn pause(&mut self) {
        if self.playing {
            self.leave_ghost();
        }
        self.resumes = mem::take(&mut self.playing);
        self.gate.target = 0.0;
    }

    /// Without a fade, for a deck not heard yet.
    pub fn silence(&mut self) {
        self.ghost = None;
        self.gate.set(0.0);
    }

    pub fn resume(&mut self) {
        if mem::take(&mut self.resumes) {
            if !self.playing {
                self.fade = 0.0;
            }
            self.playing = true;
            self.listening = false;
        }
        self.gate.target = 1.0;
    }

    /// Pauses or resumes the score's moves.
    pub fn hold(&mut self, is_held: bool) {
        self.channel.hold(is_held);
        self.tempo.hold(is_held);
    }

    /// The source frame of the beat nearest to `seconds`, or of `seconds` itself without a beat
    /// grid.
    pub fn nearest_beat(&self, seconds: f64) -> Option<f64> {
        let track = self.track.as_ref()?;
        let frame = seconds * track.sample_rate;
        let nearest = track.grid.as_ref().map_or(frame, |grid| {
            let beat = grid.frame_at(libm::round(grid.beat_at(frame)));
            // The grid extends to before the track.
            if beat < 0.0 { grid.frame_at(0.0) } else { beat }
        });
        Some(nearest.clamp(0.0, track.len()))
    }

    /// A jump by the user or a score.
    fn seek(&mut self, position: f64) {
        self.looping = None;
        self.jump(position);
    }

    fn return_to_cue(&mut self) {
        self.seek(self.cue);
        self.playing = false;
        self.listening = false;
    }

    pub fn jump(&mut self, position: f64) {
        self.leave_ghost();
        self.position = position;
        self.held = self.held.map(|_| position);
    }

    pub fn set_output_rate(&mut self, output_rate: f64) {
        self.output_rate = output_rate;
        self.channel.set_sample_rate(output_rate);
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn is_easing(&self) -> bool {
        self.channel.is_easing() || self.tempo.is_easing()
    }

    /// Excludes playing only while the cue button is held.
    pub fn is_playing(&self) -> bool {
        self.playing && !self.listening
    }

    fn is_sounding(&self) -> bool {
        self.playing || self.is_held()
    }

    /// Sets the speed change for the next `count` output frames. Call once per chunk.
    pub fn bend(&mut self, count: f64) {
        const DONE: f64 = 1e-7;
        if !self.playing || self.bend.abs() < DONE {
            self.bend = 0.0;
        }
        self.nudge = self.bend / BEND_SECONDS;
        self.bend -= self.nudge * count / self.output_rate;
    }

    /// Where the playhead will be after `count` output frames, without sync.
    pub fn position_after(&self, count: f64) -> f64 {
        if let Some(target) = self.held {
            let reach = 1.0 - libm::exp(-count / (HAND_SECONDS * self.output_rate));
            self.position + (target - self.position) * reach
        } else if self.playing {
            self.position + self.source_frames(count) * self.tempo.now * (1.0 + self.nudge)
        } else {
            self.position
        }
    }

    /// Source frames per `count` output frames at normal speed.
    pub fn source_frames(&self, count: f64) -> f64 {
        self.track
            .as_ref()
            .map_or(0.0, |track| track.sample_rate / self.output_rate * count)
    }

    pub fn grid(&self) -> Option<&BeatGrid> {
        self.track.as_ref()?.grid.as_ref()
    }

    /// Beats per minute at normal speed.
    pub fn native_bpm(&self) -> Option<f64> {
        let track = self.track.as_ref()?;
        Some(track.grid.as_ref()?.bpm(track.sample_rate))
    }

    /// Plays at `bpm`, or at half or double if nearer. `beat` is as for `apply`.
    pub fn go_at(&mut self, bpm: f64, pace: Pace, beat: f64) {
        if let Some(native) = self.native_bpm() {
            self.tempo
                .go(bpm * octave(bpm, native) / native, pace, beat);
        }
    }

    pub fn beat(&self) -> Option<f64> {
        Some(self.grid()?.beat_at(self.position))
    }

    /// Advances every move in progress. `beat` is as for `apply`.
    fn move_controls(&mut self, frames: f64, beat: f64) {
        let seconds = frames / self.output_rate;
        self.channel.advance(seconds, beat);
        self.tempo.advance(seconds);
    }

    /// Moves the playhead to the end of a chunk, stopping at the end of the track.
    fn arrive(&mut self, end: f64) {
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

    /// `render` without sound, which is most of the work.
    pub fn pass(&mut self, end: f64, beat: f64, frames: f64) {
        self.move_controls(frames, beat);
        self.channel.echo.pass();
        self.ghost = None;
        self.fade = 1.0;
        self.drift = 0.0;
        self.arrive(end);
    }

    pub fn snapshot(&self, synced: bool, replaced: bool) -> DeckSnapshot {
        let rate = self.track.as_ref().map_or(1.0, |track| track.sample_rate);
        DeckSnapshot {
            track: self.track_id(),
            replaced,
            playing: self.playing,
            resumes: self.resumes,
            synced,
            held: self.is_held(),
            position: self.position / rate,
            duration: self.track.as_ref().map_or(0.0, |track| track.len() / rate),
            cue: self.cue / rate,
            cue_action: self.cue_action(),
            listening: self.listening,
            tempo: self.tempo.now,
            nudge: self.nudge,
            bpm: self.native_bpm().map(|bpm| bpm * self.tempo.now),
            beat: self.beat(),
            monitor: self.channel.is_monitored(),
            trim_db: self.channel.trim_db.value,
            eq_db: self.channel.eq.settings(),
            filter: self.channel.filter.dial.value,
            looping: self.looping.map(|looping| LoopSnapshot {
                start: looping.start / rate,
                end: looping.end / rate,
                beats: looping.beats,
            }),
            key: self.key,
            echo: self.channel.echo.dial.value,
            fader: self.channel.fader.value,
            peak: self.channel.peak,
        }
    }
}
