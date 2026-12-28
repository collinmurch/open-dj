mod written;

use crate::{
    Command, DeckCommand, DeckId, Frame, Moment, Snapshot, Step, Track, deck::Deck, dsp::Dial,
    headphones::Headphones, range, score::Score, sync::Sync,
};
use alloc::{boxed::Box, sync::Arc};
use core::{
    f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2},
    mem,
};

pub const CHUNK: usize = 64;
/// How long going over to another engine takes: too short to notice, and too long to click.
const CHANGE_SECONDS: f64 = 0.02;
/// How many beats before its end a loop may as well have ended. Counting them is not exact.
const NEARLY_ROUND: f64 = 0.02;
/// The length of a beat while no track has any.
const USUAL_BEAT: f64 = 0.5;

pub struct Output<'a> {
    pub main: &'a mut [Frame],
    /// Headphones: monitored decks, before their faders, and as much of `main` as is wanted.
    pub cue: &'a mut [Frame],
}

#[derive(Clone, Debug)]
pub struct Engine {
    decks: [Deck; 2],
    sample_rate: f64,
    crossfader: Dial,
    headphones: Headphones,
    /// One slot, so sync cannot chain or be mutual.
    sync: Option<Sync>,
    pub(crate) score: Score,
    /// An outline of this engine that only the score has a say in. While hands change what is heard, it
    /// goes on as written, so moments come when they should, and there is something to go back to.
    /// Only an engine that has rehearsed has one.
    written: Option<Box<Engine>>,
    /// The engine this one took over from, fading out, and how much is left of it.
    leaving: Option<(Box<Engine>, f32)>,
    /// The same once it is silent, for whoever may free it.
    left: Option<Box<Engine>>,
    /// Audio is always mixed in whole chunks, so the caller's block size cannot change the mix.
    main: Box<[Frame]>,
    cue: Box<[Frame]>,
    unread: usize,
    frames: u64,
    commands: u64,
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            decks: DeckId::ALL.map(|_| Deck::new(sample_rate)),
            sample_rate,
            crossfader: Dial::new(0.5, range::CROSSFADER),
            headphones: Headphones::new(),
            sync: None,
            score: Score::default(),
            written: None,
            leaving: None,
            left: None,
            main: [Frame::default(); CHUNK].into(),
            cue: [Frame::default(); CHUNK].into(),
            unread: 0,
            frames: 0,
            commands: 0,
        }
    }

    /// Applies `commands`, then fills both buses. Never allocates, blocks or frees.
    pub fn render(&mut self, commands: impl IntoIterator<Item = Command>, output: Output<'_>) {
        assert_eq!(output.main.len(), output.cue.len());
        for command in commands {
            self.apply(command);
            self.commands += 1;
        }
        for (main, cue) in output.main.iter_mut().zip(output.cue) {
            if self.unread == 0 {
                self.render_chunk();
                self.headphones
                    .run(&self.main, &mut self.cue, self.sample_rate);
            }
            let index = CHUNK - self.unread;
            (*main, *cue) = (self.main[index], self.cue[index]);
            self.unread -= 1;
            self.frames += 1;
        }
    }

    /// For moving to an output that runs at another rate. The mix carries on where it was.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate;
        for deck in &mut self.decks {
            deck.set_output_rate(sample_rate);
        }
        if let Some(written) = &mut self.written {
            written.set_sample_rate(sample_rate);
        }
    }

    /// What is left of an engine this one took over from. Take it after rendering, and free it where
    /// that may take time.
    pub fn take_left(&mut self) -> Option<Box<Engine>> {
        self.left.take()
    }

    /// Holding these keeps the engine from being the one to free them.
    pub fn tracks(&self) -> impl Iterator<Item = &Arc<Track>> {
        let written = self.written.iter().flat_map(|written| &written.decks);
        let decks = self.decks.iter().chain(written);
        let on_decks = decks.filter_map(|deck| deck.track.as_ref());
        on_decks.chain(self.score.tracks())
    }

    /// How much the echo that lasts longest fades in a chunk, as a power of e. `None` while there is
    /// none.
    pub(crate) fn echo_fades(&self) -> Option<f32> {
        let fades = self
            .decks
            .iter()
            .filter_map(|deck| deck.channel.echo.fades(CHUNK));
        fades.reduce(f32::min)
    }

    /// Where it has got to, without what takes up nearly all of its size: sound, tracks and steps
    /// still to do. It can go on, but not be heard.
    pub(crate) fn outline(&self) -> Self {
        let mut outline = self.clone();
        outline.score.empty(false);
        (outline.main, outline.cue) = Default::default();
        for deck in &mut outline.decks {
            deck.track = None;
            deck.channel.echo.empty(false);
        }
        outline
    }

    /// The engine this is an outline of, after it did the steps `before`, with none still to do.
    pub(crate) fn filled_in(&self, before: &[Step]) -> Self {
        let Self { main, cue, .. } = Self::new(self.sample_rate);
        let mut engine = Self {
            main,
            cue,
            ..self.clone()
        };
        engine.score.empty(true);
        for (id, deck) in DeckId::ALL.into_iter().zip(&mut engine.decks) {
            deck.track = before.iter().rev().find_map(|step| match step {
                Step::Deck(on, DeckCommand::Load(track)) if *on == id => Some(track.clone()),
                _ => None,
            });
            deck.channel.echo.empty(true);
        }
        engine
    }

    fn become_other(&mut self, mut other: Box<Self>) {
        if other.sample_rate != self.sample_rate {
            other.set_sample_rate(self.sample_rate);
        }
        (other.frames, other.commands) = (self.frames, self.commands);
        mem::swap(self, &mut *other);
        // What has been mixed is heard to its end.
        mem::swap(&mut self.main, &mut other.main);
        mem::swap(&mut self.cue, &mut other.cue);
        self.unread = other.unread;
        for (deck, before) in self.decks.iter_mut().zip(&other.decks) {
            deck.channel.keep_monitor(&before.channel);
        }
        self.headphones = other.headphones.clone();
        // One that was still fading out goes with the one it made way for.
        let is_held = other.score.is_held;
        self.leaving = Some((other, 1.0));
        if is_held {
            self.apply(Command::Pause);
            self.decks.iter_mut().for_each(Deck::silence);
        }
    }

    /// In frames per second.
    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn snapshot(&self) -> Snapshot {
        let follower = self.follower();
        Snapshot {
            decks: DeckId::ALL.map(|id| {
                self.decks[id as usize].snapshot(follower == Some(id), self.is_replaced(id))
            }),
            crossfader: self.crossfader.value,
            headphone_mix: self.headphones.mix.value,
            headphone_volume: self.headphones.volume.value,
            easing: self.crossfader.is_easing()
                || self.headphones.is_easing()
                || self.decks.iter().any(Deck::is_easing),
            strays: self.strays(),
            paused: self.score.is_held,
            beat: self.as_written().beat(),
            frames: self.frames,
            commands: self.commands,
            performed: self.score.performed,
            waited: self.score.seconds,
            to_perform: self.score.len(),
        }
    }

    /// Puts an engine that is done with where it can be taken from, with any that is there already.
    fn leave(&mut self, mut engine: Box<Self>) {
        let mut last = &mut engine;
        while last.left.is_some() {
            last = last.left.as_mut().unwrap();
        }
        last.left = self.left.take();
        self.left = Some(engine);
    }

    fn follower(&self) -> Option<DeckId> {
        self.sync.as_ref().map(Sync::follower)
    }

    pub(crate) fn apply(&mut self, command: Command) {
        self.apply_in(command, self.beat());
    }

    /// `beat` is how many seconds one lasts, for moves measured in them.
    fn apply_in(&mut self, command: Command, beat: f64) {
        match command {
            Command::Crossfader(value, pace) => {
                self.crossfader.go(value, pace.seconds(beat));
            }
            Command::Bpm(bpm, pace) => {
                for deck in &mut self.decks {
                    deck.go_at(bpm, pace, beat);
                }
            }
            Command::HeadphoneMix(value, pace) => {
                self.headphones.mix.go(value, pace.seconds(beat));
            }
            Command::HeadphoneVolume(value, pace) => {
                self.headphones.volume.go(value, pace.seconds(beat));
            }
            Command::Later(step) => self.score.add(step),
            Command::Rewrite(from) => self.score.rewrite(from),
            Command::Become(other) => self.become_other(other),
            Command::DropScore => {
                self.score.clear();
                if let Some(written) = self.written.take() {
                    self.leave(written);
                }
                self.hold(false);
            }
            // Again, it must not forget what it stopped.
            Command::Pause if self.score.is_held && self.decks.iter().all(|deck| !deck.playing) => {
            }
            Command::Pause => {
                for id in DeckId::ALL {
                    self.apply(Command::Deck(id, DeckCommand::ReleaseCue));
                }
                self.score.is_held = true;
                self.hold(true);
                self.decks.iter_mut().for_each(Deck::pause);
            }
            Command::Resume => {
                self.score.is_held = false;
                self.hold(false);
                self.decks.iter_mut().for_each(Deck::resume);
            }
            Command::Restore => self.restore(),
            Command::Settle => {
                self.crossfader.settle();
                for deck in &mut self.decks {
                    deck.settle();
                }
            }
            Command::Deck(id, command) => self.apply_to_deck(id, command, beat),
        }
    }

    /// Tells a deck, and sync as much of it as matters there.
    fn apply_to_deck(&mut self, id: DeckId, command: DeckCommand, beat: f64) {
        match command {
            DeckCommand::Roll(None) => {
                let beats = self.decks[id as usize].end_roll();
                if let Some(sync) = &mut self.sync {
                    sync.went_round(id, -beats);
                }
                return;
            }
            // Let go just as it comes round, a loop has come round.
            DeckCommand::Loop(None) => self.go_round(id, NEARLY_ROUND),
            _ => {}
        }
        match command {
            DeckCommand::ToggleSync => {
                let following = self.follower() == Some(id);
                self.sync = (!following).then(|| Sync::new(id));
            }
            DeckCommand::Sync(true) => {
                if self.follower() != Some(id) {
                    self.sync = Some(Sync::new(id));
                }
            }
            DeckCommand::Sync(false) => {
                self.sync.take_if(|sync| sync.follower() == id);
            }
            DeckCommand::Tempo(..) => {
                self.sync.take_if(|sync| sync.follower() == id);
                // It may have been on its way somewhere with this one.
                self.decks[id.other() as usize].tempo.settle();
            }
            DeckCommand::ReleaseCue if !self.decks[id as usize].listening => {}
            DeckCommand::Load(_)
            | DeckCommand::TogglePlay
            | DeckCommand::Play(_)
            | DeckCommand::Cue
            | DeckCommand::ReleaseCue
            | DeckCommand::SeekSeconds(_)
            | DeckCommand::SeekBeat(_)
            | DeckCommand::CueBeat(_)
            | DeckCommand::Loop(None)
            | DeckCommand::Grab
            | DeckCommand::Release
            | DeckCommand::JumpBeats(_) => {
                if let Some(sync) = &mut self.sync {
                    sync.disturb(id);
                }
            }
            _ => {}
        }
        let is_sync = matches!(command, DeckCommand::Sync(_) | DeckCommand::ToggleSync);
        self.decks[id as usize].apply(command, beat);
        if is_sync && self.follower() == Some(id) {
            self.go_along(id);
        }
    }

    /// Sends a deck where the tempo of the other is going, to get there even if that one stops.
    fn go_along(&mut self, id: DeckId) {
        let leader = &self.decks[id.other() as usize];
        if let Some(((tempo, pace), native)) = leader.tempo.going().zip(leader.native_bpm()) {
            let deck = &mut self.decks[id as usize];
            deck.go_at(tempo * native, pace, 0.0);
            deck.tempo.hold(self.score.is_held);
        }
    }

    /// Whether what a score is moving waits, or goes on.
    fn hold(&mut self, is_held: bool) {
        self.crossfader.hold(is_held);
        for deck in &mut self.decks {
            deck.hold(is_held);
        }
    }

    fn go_round(&mut self, id: DeckId, early: f64) {
        let beats = self.decks[id as usize].go_round(early);
        if let Some(sync) = self.sync.as_mut().filter(|_| beats > 0.0) {
            sync.went_round(id, beats);
        }
    }

    /// How long a beat lasts now, on the deck that sets the tempo.
    fn beat(&self) -> f64 {
        let deck = &self.decks[self.leader() as usize];
        deck.native_bpm()
            .map_or(USUAL_BEAT, |bpm| 60.0 / (bpm * deck.tempo.now))
    }

    /// The deck that sets the tempo.
    fn leader(&self) -> DeckId {
        let leads = |id: &DeckId| {
            let follows = self.follower() == Some(*id);
            let deck = &self.decks[*id as usize];
            (deck.playing, !follows, deck.track.is_some())
        };
        let [a, b] = DeckId::ALL;
        if leads(&b) > leads(&a) { b } else { a }
    }

    /// Does whatever in the score is due.
    pub(crate) fn perform(&mut self) {
        if self.score.is_held {
            return;
        }
        while let Some(step) = self.score.next() {
            if let Step::Wait(moment) = *step {
                let late = self.late_for(moment);
                // A rounding error is not a reason to wait for another chunk.
                if late < -1e-6 {
                    return;
                }
                let beat = self.as_written().beat();
                // Passed long ago, it was a place to be beyond, not a moment to count from.
                let late = if late < beat { late.max(0.0) } else { 0.0 };
                self.score.moment_passed(late, beat);
            }
            if let Some(command) = self.score.take().and_then(Step::command) {
                self.follow(command);
            }
        }
    }

    /// How many seconds ago a moment was. Negative while it is still to come.
    fn late_for(&self, moment: Moment) -> f64 {
        match moment {
            Moment::Seconds(length) => self.score.seconds - length,
            Moment::Beats(length) => (self.score.beats - length) * self.as_written().beat(),
            Moment::Reaches(id, seconds) => {
                let deck = &self.as_written().decks[id as usize];
                let target = deck.nearest_beat(seconds).unwrap_or(0.0);
                (deck.position - target)
                    / deck.source_frames(1.0).max(1e-9)
                    / self.sample_rate
                    / deck.tempo.now
            }
        }
    }

    fn render_chunk(&mut self) {
        self.perform();
        self.main.fill(Frame::default());
        self.cue.fill(Frame::default());
        self.unread = CHUNK;
        self.advance(true);

        let Some((mut before, mut level)) = self.leaving.take() else {
            return;
        };
        before.render_chunk();
        let step = 1.0 / (CHANGE_SECONDS * self.sample_rate) as f32;
        for index in 0..CHUNK {
            level = (level - step).max(0.0);
            for (ours, theirs) in [(&mut self.main, &before.main), (&mut self.cue, &before.cue)] {
                for ch in 0..2 {
                    ours[index][ch] += (theirs[index][ch] - ours[index][ch]) * level;
                }
            }
        }
        if level > 0.0 {
            self.leaving = Some((before, level));
        } else {
            self.leave(before);
        }
    }

    /// Goes on by one chunk, and mixes it if it is to be heard.
    pub(crate) fn advance(&mut self, heard: bool) {
        let mut frames = CHUNK as f64;
        if !self.score.is_held {
            frames *= self.rate();
            if let Some(written) = &mut self.written {
                written.go_on(frames, false);
            }
        }
        self.go_on(CHUNK as f64, heard);
        let beat = self.as_written().beat();
        self.score.advance(frames / self.sample_rate, beat);
    }

    /// Moves everything on by so many frames, which are a chunk if they are to be heard.
    fn go_on(&mut self, frames: f64, heard: bool) {
        for deck in &mut self.decks {
            deck.bend(frames);
        }
        let ends = match &mut self.sync {
            Some(sync) => sync.advance(&mut self.decks, frames),
            None => self
                .decks
                .each_ref()
                .map(|deck| deck.position_after(frames)),
        };

        self.crossfader.advance(frames / self.sample_rate);
        let beat = self.beat();
        if heard {
            self.mix(ends, beat);
        } else {
            for (deck, end) in self.decks.iter_mut().zip(ends) {
                deck.pass(end, beat, frames);
            }
        }
        for id in DeckId::ALL {
            self.go_round(id, 0.0);
        }
    }

    /// Mixes a chunk of the decks while each goes to its end of it.
    fn mix(&mut self, ends: [f64; 2], beat: f64) {
        // In the middle both decks are as loud as they get, so that cutting one in leaves the other
        // alone. Two at once are twice as strong, which leaves this much for each.
        let toward_b = self.crossfader.value * 2.0 - 1.0;
        let crossfade =
            [toward_b, -toward_b].map(|away| libm::cosf(away.max(0.0) * FRAC_PI_2) * FRAC_1_SQRT_2);
        for ((deck, end), gain) in self.decks.iter_mut().zip(ends).zip(crossfade) {
            deck.render(end, gain, beat, &mut self.main, &mut self.cue);
        }
    }
}
