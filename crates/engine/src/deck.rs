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

/// How soon a bend is over, and the most it changes the speed.
const BEND_SECONDS: f64 = 0.08;
const STEEPEST_BEND: f64 = 0.08;
/// How closely a held track follows the hand: smooth between screen frames, but not sluggish.
const HAND_SECONDS: f64 = 0.015;

#[derive(Clone, Debug)]
pub struct Deck {
    pub track: Option<Arc<Track>>,
    /// Playhead in source frames. Negative before the track starts.
    pub position: f64,
    /// How many source frames the sound is ahead of the playhead. It goes at the speed that puts it
    /// in the wanted key, while the playhead goes at the tempo.
    drift: f64,
    /// In semitones.
    key: f64,
    pub playing: bool,
    /// Stopped only until everything goes on again.
    pub resumes: bool,
    /// Closed to silence what goes on after a deck has stopped, such as an echo, while all is paused.
    gate: Smooth,
    pub tempo: Tempo,
    looping: Option<Loop>,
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

    /// `beat` is how many seconds one lasts, for moves measured in them.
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
            // The mixer ends it, as sync has to know how far that jumps.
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
            // Sync sets the tempo from here on.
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

    /// Plays from the cue until its button is let go.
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

    /// Whether it plays the same as `other`, from the same place. If not, one could be told from the
    /// other whatever their sliders were.
    pub fn is_in_place(&self, other: &Self) -> bool {
        /// Too little to notice.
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

    /// Whether every slider but the tempo is where it is on `other`.
    pub fn is_set_like(&self, other: &Self) -> bool {
        self.key == other.key && self.channel.is_set_like(&other.channel)
    }

    /// Goes on with what `other` plays, from where it is, or `waits` there for `resume`.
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

    /// Goes to where the sliders of `other` are, and on with them.
    pub fn put_like(&mut self, other: &Self) {
        self.channel.put_like(&other.channel);
        self.key = other.key;
        self.tempo = other.tempo;
    }

    /// Stops everything that is on its way somewhere.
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

    /// At once, for one that has not been heard yet.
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

    /// Whether what a score is moving waits, or goes on.
    pub fn hold(&mut self, is_held: bool) {
        self.channel.hold(is_held);
        self.tempo.hold(is_held);
    }

    /// The source frame of the beat nearest to `seconds` in, or of `seconds` if there are no beats.
    pub fn nearest_beat(&self, seconds: f64) -> Option<f64> {
        let track = self.track.as_ref()?;
        let frame = seconds * track.sample_rate;
        let nearest = track.grid.as_ref().map_or(frame, |grid| {
            let beat = grid.frame_at(libm::round(grid.beat_at(frame)));
            // The beats go on before the track does.
            if beat < 0.0 { grid.frame_at(0.0) } else { beat }
        });
        Some(nearest.clamp(0.0, track.len()))
    }

    /// Where the user, or a score, sends the playhead.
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

    /// And not only until the cue button is released.
    pub fn is_playing(&self) -> bool {
        self.playing && !self.listening
    }

    fn is_sounding(&self) -> bool {
        self.playing || self.is_held()
    }

    /// Sets the speed change for the next `count` output frames. Call once for each chunk.
    pub fn bend(&mut self, count: f64) {
        const DONE: f64 = 1e-7;
        if !self.playing || self.bend.abs() < DONE {
            self.bend = 0.0;
        }
        self.nudge = self.bend / BEND_SECONDS;
        self.bend -= self.nudge * count / self.output_rate;
    }

    /// Where the playhead will be after `count` output frames, left to itself.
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

    /// Goes at this many beats per minute, or as near as half or twice as many come. `beat` is as for
    /// `apply`.
    pub fn go_at(&mut self, bpm: f64, pace: Pace, beat: f64) {
        if let Some(native) = self.native_bpm() {
            self.tempo
                .go(bpm * octave(bpm, native) / native, pace, beat);
        }
    }

    pub fn beat(&self) -> Option<f64> {
        Some(self.grid()?.beat_at(self.position))
    }

    /// Moves every control that is on its way somewhere. `beat` is how many seconds one lasts.
    fn move_controls(&mut self, frames: f64, beat: f64) {
        let seconds = frames / self.output_rate;
        self.channel.advance(seconds, beat);
        self.tempo.advance(seconds);
    }

    /// Goes to the end of a chunk, and stops at the end of the track.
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

    /// As `render`, but nothing is heard, which is most of the work.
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
