use crate::{
    BeatGrid, CueAction, DeckCommand, DeckSnapshot, Frame, LoopSnapshot, Pace, Track, TrackId,
    dsp::{Dial, EASE_SECONDS, Echo, Eq, Filter, Smooth, db_to_gain},
    range,
};
use alloc::sync::Arc;
use core::mem;

/// How soon a bend is over, and the most it changes the speed.
const BEND_SECONDS: f64 = 0.08;
const STEEPEST_BEND: f64 = 0.08;
/// How far tempo eases in `EASE_SECONDS`: from one end of its slider to the other.
const TEMPO_EASE: f64 = 0.2;
const DECLICK_SECONDS: f64 = 0.004;
/// How closely a held track follows the hand: smooth between screen frames, but not sluggish.
const HAND_SECONDS: f64 = 0.015;
/// How long it takes to come back into step with the playhead, which has to be over by the beat.
const SPLICE_SECONDS: f64 = 0.01;
/// The furthest the sound is from the playhead before it comes back without waiting for a beat.
const MOST_DRIFT_SECONDS: f64 = 0.015;

/// What a deck was playing before a discontinuity, fading out under what replaced it.
#[derive(Clone, Debug)]
struct Ghost {
    track: Arc<Track>,
    position: f64,
    step: f64,
    gain: f32,
    /// How long it takes to fade out.
    seconds: f64,
}

/// A stretch of the track that repeats, in source frames.
#[derive(Clone, Copy, Debug)]
struct Loop {
    start: f64,
    beats: f64,
    end: f64,
    /// Of a roll, how much of the track has gone by unheard.
    missed: Option<f64>,
}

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
    /// How fast the sound goes, against how it was recorded.
    pitch: f64,
    pub playing: bool,
    /// Stopped only until everything goes on again.
    pub resumes: bool,
    /// Closed to silence what goes on after a deck has stopped, such as an echo, while all is paused.
    gate: Smooth,
    pub tempo: f64,
    tempo_goal: Option<f64>,
    /// Paused on its way there.
    is_tempo_held: bool,
    /// How far tempo eases in a second.
    tempo_speed: f64,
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
    trim_db: Dial,
    trim: Smooth,
    eq: Eq,
    filter: Filter,
    fader: Dial,
    pub echo: Echo,
    level: Smooth,
    monitor: Smooth,
    peak: f32,
}

impl Deck {
    pub fn new(output_rate: f64) -> Self {
        Self {
            track: None,
            position: 0.0,
            drift: 0.0,
            key: 0.0,
            pitch: 1.0,
            playing: false,
            resumes: false,
            gate: Smooth::new(1.0),
            tempo: 1.0,
            tempo_goal: None,
            is_tempo_held: false,
            tempo_speed: 0.0,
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
            trim_db: Dial::new(0.0, range::TRIM_DB),
            trim: Smooth::new(1.0),
            eq: Eq::new(output_rate),
            filter: Filter::new(output_rate),
            fader: Dial::new(1.0, range::FADER),
            echo: Echo::new(output_rate),
            level: Smooth::new(1.0),
            monitor: Smooth::new(0.0),
            peak: 0.0,
        }
    }

    /// `beat` is how many seconds one lasts, for moves measured in them.
    pub fn apply(&mut self, command: DeckCommand, beat: f64) {
        match command {
            DeckCommand::Load(track) => {
                self.leave_ghost();
                self.track = Some(track);
                self.position = 0.0;
                self.cue = 0.0;
                self.looping = None;
                self.tempo = 1.0;
                self.key = 0.0;
                self.pitch = 1.0;
                self.tempo_goal = None;
                self.playing = false;
                self.resumes = false;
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
                self.resumes = false;
                self.fade = 0.0;
            }
            DeckCommand::Play(playing) => {
                if playing != self.is_playing() {
                    self.apply(DeckCommand::TogglePlay, beat);
                }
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
            DeckCommand::Grab => {
                if self.track.is_some() && self.held.is_none() {
                    if self.drift != 0.0 {
                        self.leave_ghost();
                    }
                    self.looping = None;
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
                    self.seek(target);
                }
            }
            DeckCommand::Tempo(tempo, Pace::AT_ONCE) => {
                self.tempo = tempo.clamp(*range::TEMPO.start(), *range::TEMPO.end());
                self.tempo_goal = None;
            }
            DeckCommand::Tempo(tempo, pace) => {
                let goal = tempo.clamp(*range::TEMPO.start(), *range::TEMPO.end());
                self.tempo_speed = match pace.seconds(beat) {
                    Some(seconds) => (goal - self.tempo).abs() / seconds.max(1e-3),
                    None => TEMPO_EASE / EASE_SECONDS,
                };
                self.tempo_goal = Some(goal);
                self.is_tempo_held = false;
            }
            DeckCommand::Bpm(bpm, pace) => {
                if let Some(native) = self.native_bpm() {
                    self.apply(DeckCommand::Tempo(bpm / native, pace), beat);
                }
            }
            DeckCommand::Key(semitones) => {
                let semitones = semitones.clamp(*range::KEY.start(), *range::KEY.end());
                self.key = libm::round(semitones);
                self.pitch = libm::exp2(self.key / 12.0);
            }
            DeckCommand::Bend(seconds) => {
                let most = STEEPEST_BEND * BEND_SECONDS;
                self.bend = (self.bend + seconds).clamp(-most, most);
            }
            DeckCommand::ToggleMonitor => self.monitor.target = 1.0 - self.monitor.target,
            DeckCommand::TrimDb(db, pace) => self.trim_db.go(db, pace.seconds(beat)),
            DeckCommand::EqDb(band, db, pace) => self.eq.go(band, db, pace.seconds(beat)),
            DeckCommand::Fader(level, pace) => self.fader.go(level, pace.seconds(beat)),
            DeckCommand::Filter(amount, pace) => {
                self.filter.dial.go(amount, pace.seconds(beat));
            }
            DeckCommand::Echo(amount, pace) => self.echo.dial.go(amount, pace.seconds(beat)),
            // Sync sets the tempo from here on.
            DeckCommand::ToggleSync | DeckCommand::Sync(_) => self.tempo_goal = None,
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

    /// Is heard in the headphones as `other` was, which is up to whoever wears them, not the mix.
    pub fn keep_monitor(&mut self, other: &Self) {
        self.monitor = other.monitor;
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
        self.key == other.key
            && self.trim_db.is_like(&other.trim_db)
            && self.fader.is_like(&other.fader)
            && self.filter.dial.is_like(&other.filter.dial)
            && self.echo.dial.is_like(&other.echo.dial)
            && self.eq.is_like(&other.eq)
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
        self.trim_db = other.trim_db.clone();
        self.fader = other.fader.clone();
        self.filter.dial = other.filter.dial.clone();
        self.echo.dial = other.echo.dial.clone();
        self.eq.put_like(&other.eq);
        (self.key, self.pitch) = (other.key, other.pitch);
        self.take_tempo(other);
    }

    pub fn take_tempo(&mut self, other: &Self) {
        self.tempo = other.tempo;
        self.tempo_goal = other.tempo_goal;
        self.tempo_speed = other.tempo_speed;
        self.is_tempo_held = other.is_tempo_held;
    }

    /// Stops everything that is on its way somewhere.
    pub fn settle(&mut self) {
        self.tempo_goal = None;
        self.dials().into_iter().for_each(Dial::settle);
        self.eq.settle();
    }

    /// All but those of the EQ, which has its own.
    fn dials(&mut self) -> [&mut Dial; 4] {
        [
            &mut self.trim_db,
            &mut self.fader,
            &mut self.filter.dial,
            &mut self.echo.dial,
        ]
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
        for dial in self.dials() {
            dial.hold(is_held);
        }
        self.eq.hold(is_held);
        self.is_tempo_held = is_held;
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

    fn start_loop(&mut self, beats: f64, rolling: bool) {
        let Some(grid) = self.grid() else { return };
        let beats = beats.clamp(*range::LOOP.start(), *range::LOOP.end());
        let start = match self.looping {
            Some(looping) => grid.beat_at(looping.start),
            // A short loop starts from a part of a beat as long as it is.
            None => {
                let part = beats.min(1.0);
                libm::round(grid.beat_at(self.position) / part) * part
            }
        };
        self.looping = Some(Loop {
            start: grid.frame_at(start),
            beats,
            end: grid.frame_at(start + beats),
            missed: rolling.then(|| {
                self.looping
                    .and_then(|looping| looping.missed)
                    .unwrap_or(0.0)
            }),
        });
    }

    /// Goes back to the start of a loop that has come to its end, or is `early` by so many beats.
    /// Returns by how many beats.
    pub fn go_round(&mut self, early: f64) -> f64 {
        let Some(Loop {
            start, beats, end, ..
        }) = self.looping
        else {
            return 0.0;
        };
        let rounds = libm::floor((self.position - start) / (end - start) + early / beats);
        if !self.playing || self.is_held() || rounds < 1.0 {
            return 0.0;
        }
        let back = rounds * (end - start);
        self.jump(self.position - back);
        if let Some(Loop {
            missed: Some(missed),
            ..
        }) = &mut self.looping
        {
            *missed += back;
        }
        rounds * beats
    }

    /// Goes to where the track would be without its roll. Returns by how many beats.
    pub fn end_roll(&mut self) -> f64 {
        let Some(missed) = self.looping.and_then(|looping| looping.missed) else {
            return 0.0;
        };
        self.looping = None;
        if missed == 0.0 {
            return 0.0;
        }
        let before = self.beat();
        self.jump(
            (self.position + missed).min(self.track.as_ref().map_or(0.0, |track| track.len())),
        );
        let after = self.beat();
        after
            .zip(before)
            .map_or(0.0, |(after, before)| after - before)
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

    /// Leaves the sound with the playhead.
    fn leave_ghost(&mut self) {
        self.ghost = match &self.track {
            Some(track) if self.is_sounding() => Some(Ghost {
                track: track.clone(),
                position: self.position + self.drift,
                step: self.step,
                gain: self.fade as f32 * self.motion.current(),
                seconds: DECLICK_SECONDS,
            }),
            _ => None,
        };
        self.fade = 0.0;
        self.drift = 0.0;
    }

    /// Brings the sound back to the playhead just before a beat, so that beats are heard whole and
    /// on time.
    fn keep_in_step(&mut self, chunk: f64, step: f64) {
        /// Too little to hear.
        const IN_STEP_SECONDS: f64 = 0.001;
        let Some(track) = self.track.clone() else {
            return;
        };
        let drift = self.drift.abs() / track.sample_rate;
        if drift < IN_STEP_SECONDS || self.fade < 1.0 {
            return;
        }
        let beat_is_near = track.grid.as_ref().is_some_and(|grid| {
            let next = grid.frame_at(libm::ceil(grid.beat_at(self.position)));
            // Whichever of the two gets there first.
            let ahead = self.position + self.drift.max(0.0);
            let seconds = (next - ahead) / (step * self.output_rate);
            seconds < SPLICE_SECONDS + 2.0 * chunk
        });
        if beat_is_near || drift > MOST_DRIFT_SECONDS {
            let heard = self.position + self.drift;
            let length = SPLICE_SECONDS * track.sample_rate;
            let drift = track.most_alike(heard, self.position, length) - self.position;
            self.leave_ghost();
            self.drift = drift;
            if let Some(ghost) = &mut self.ghost {
                ghost.seconds = SPLICE_SECONDS;
            }
        }
    }

    pub fn set_output_rate(&mut self, output_rate: f64) {
        self.output_rate = output_rate;
        self.eq.set_sample_rate(output_rate);
        self.filter.set_sample_rate(output_rate);
        self.echo.set_sample_rate(output_rate);
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn is_easing(&self) -> bool {
        self.eq.is_easing()
            || self.trim_db.is_easing()
            || self.fader.is_easing()
            || self.filter.dial.is_easing()
            || self.echo.dial.is_easing()
            || (self.tempo_goal.is_some() && !self.is_tempo_held)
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
            self.position + self.source_frames(count) * self.tempo * (1.0 + self.nudge)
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

    pub fn beat(&self) -> Option<f64> {
        Some(self.grid()?.beat_at(self.position))
    }

    /// Moves every control that is on its way somewhere. `beat` is how many seconds one lasts.
    fn move_controls(&mut self, frames: f64, beat: f64) {
        let seconds = frames / self.output_rate;
        self.eq.advance(seconds);
        for dial in self.dials() {
            dial.advance(seconds);
        }
        self.echo.glide(beat);
        if let Some(goal) = self.tempo_goal
            && !self.is_tempo_held
        {
            let step = self.tempo_speed * seconds;
            self.tempo += (goal - self.tempo).clamp(-step, step);
            self.tempo_goal.take_if(|goal| *goal == self.tempo);
        }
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
        self.echo.pass();
        self.ghost = None;
        self.fade = 1.0;
        self.drift = 0.0;
        self.arrive(end);
    }

    /// Mixes one chunk into the buses while the playhead moves to `end`. `beat` is how many seconds
    /// one lasts.
    pub fn render(
        &mut self,
        end: f64,
        crossfade: f32,
        beat: f64,
        main: &mut [Frame],
        cue: &mut [Frame],
    ) {
        let frames = main.len();
        let per_frame = Smooth::coefficient(self.output_rate, 1);
        let seconds = frames as f64 / self.output_rate;
        self.move_controls(frames as f64, beat);
        self.eq.glide(frames);
        self.filter.glide(frames);
        self.trim.target = db_to_gain(self.trim_db.value);
        self.level.target = self.fader.value * crossfade;

        let mut step = (end - self.position) / frames as f64;
        let in_key = self.playing && !self.is_held() && step > 0.0;
        if in_key {
            self.keep_in_step(seconds, step);
        }
        let start = self.position + self.drift;
        if in_key {
            let sound = self.source_frames(1.0) * self.pitch;
            let behind = (sound - step) * frames as f64;
            step = sound;
            self.drift += behind;
        }
        self.step = step;
        if self.is_held() {
            let speed = step.abs() / self.source_frames(1.0);
            self.motion.target = (4.0 * speed).min(1.0) as f32;
        }
        let sounding = self.is_sounding();
        if sounding {
            self.gate.target = 1.0;
        }
        let ghost = self.ghost.as_ref();
        let fade_seconds = ghost.map_or(DECLICK_SECONDS, |ghost| ghost.seconds);
        let fade_step = 1.0 / (fade_seconds * self.output_rate);
        let mut peak = 0.0f32;
        // An echo that cannot be heard waits, to go on with the rest.
        let is_shut = self.gate.target == 0.0 && self.gate.is_settled() && self.ghost.is_none();
        let audible = if is_shut { 0 } else { frames };

        for (index, (main, cue)) in main.iter_mut().zip(cue).take(audible).enumerate() {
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
            let channel = self.filter.run(channel);
            let heard = channel.map(|sample| sample * level);
            let gate = self.gate.step(per_frame);
            let heard = self.echo.run(heard, per_frame).map(|sample| sample * gate);
            for ch in 0..2 {
                main[ch] += heard[ch];
                cue[ch] += channel[ch] * monitor;
                peak = peak.max(heard[ch].abs());
            }
        }

        if self.fade >= 1.0 {
            self.ghost = None;
        }
        let release = libm::expf(-(frames as f32) / (0.3 * self.output_rate as f32));
        self.peak = peak.max(self.peak * release);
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
            tempo: self.tempo,
            nudge: self.nudge,
            bpm: self.native_bpm().map(|bpm| bpm * self.tempo),
            beat: self.beat(),
            monitor: self.monitor.target > 0.5,
            trim_db: self.trim_db.value,
            eq_db: self.eq.settings(),
            filter: self.filter.dial.value,
            looping: self.looping.map(|looping| LoopSnapshot {
                start: looping.start / rate,
                end: looping.end / rate,
                beats: looping.beats,
            }),
            key: self.key,
            echo: self.echo.dial.value,
            fader: self.fader.value,
            peak: self.peak,
        }
    }
}
