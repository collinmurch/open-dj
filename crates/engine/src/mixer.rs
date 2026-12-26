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
/// Tempos nearer to each other than this are shown as the same.
const SAME_TEMPO: f64 = 2e-4;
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
        let fades = self.decks.iter().filter_map(|deck| deck.echo.fades(CHUNK));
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
            deck.echo.empty(false);
        }
        outline
    }

    /// From now on, hands change only what is heard. For an engine that has yet to be touched.
    pub(crate) fn keep_as_written(&mut self) {
        let mut written = self.outline();
        for (deck, heard) in written.decks.iter_mut().zip(&self.decks) {
            deck.track = heard.track.clone();
        }
        self.written = Some(Box::new(written));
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
            deck.echo.empty(true);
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
            deck.keep_monitor(before);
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

    /// As the score alone would have it.
    fn as_written(&self) -> &Self {
        self.written.as_deref().unwrap_or(self)
    }

    fn follower(&self) -> Option<DeckId> {
        self.sync.as_ref().map(Sync::follower)
    }

    /// Whether a hand has put another track on a deck than the score did.
    fn is_replaced(&self, id: DeckId) -> bool {
        let track = |engine: &Self| engine.decks[id as usize].track_id();
        track(self) != track(self.as_written())
    }

    /// Whether hands have made anything other than as written.
    fn strays(&self) -> bool {
        let Some(written) = &self.written else {
            return false;
        };
        let follower = self.follower();
        let is_as_written = |id: DeckId| {
            let (deck, written) = (&self.decks[id as usize], &written.decks[id as usize]);
            // What follows another has no tempo of its own.
            let is_at_tempo =
                follower == Some(id) || (deck.tempo - written.tempo).abs() < SAME_TEMPO;
            is_at_tempo && deck.is_in_place(written) && deck.is_set_like(written)
        };
        follower != written.follower()
            || !self.crossfader.is_like(&written.crossfader)
            || !DeckId::ALL.into_iter().all(is_as_written)
    }

    /// Makes everything as written.
    fn restore(&mut self) {
        let Some(written) = &self.written else { return };
        let is_paused = self.score.is_held;
        for (deck, written) in self.decks.iter_mut().zip(&written.decks) {
            if !deck.is_in_place(written) {
                deck.take_place(written, is_paused);
            }
            deck.put_like(written);
            match is_paused {
                true if deck.resumes => {}
                true => deck.pause(),
                false => deck.resume(),
            }
        }
        self.crossfader = written.crossfader.clone();
        self.sync = written.sync.clone();
        self.hold(is_paused);
    }

    /// Does part of the score, which has the last word on whatever it is about. Only a track that is not
    /// there cannot be told anything, until the next is loaded.
    fn follow(&mut self, command: Command) {
        let beat = self.as_written().beat();
        // However fast a hand has made the music, a move takes as many beats of it.
        let heard_beat = beat / self.rate();
        let Some(written) = &mut self.written else {
            return self.apply_in(command, beat);
        };
        let Command::Deck(id, part) = &command else {
            written.apply_in(command.clone(), beat);
            return self.apply_in(command, heard_beat);
        };
        let (id, part) = (*id, part.clone());
        let deck = &self.decks[id as usize];
        let is_replaced = deck.track_id() != written.decks[id as usize].track_id();
        let is_in_place = deck.is_in_place(&written.decks[id as usize]);
        written.apply_in(Command::Deck(id, part.clone()), beat);
        match part {
            DeckCommand::Load(_) => {
                self.apply_in(command, heard_beat);
                self.take_sync(id, true);
            }
            _ if is_replaced => {}
            DeckCommand::Play(_) | DeckCommand::SeekBeat(_) | DeckCommand::CueBeat(_)
                if !is_in_place =>
            {
                self.decks[id as usize].take_place(&written.decks[id as usize], false);
                self.take_sync(id, false);
            }
            _ => self.apply_in(command, heard_beat),
        }
    }

    /// Makes a deck that is back in place follow, or lead, as written. If a hand has moved the other,
    /// this one is lined up with it.
    fn take_sync(&mut self, id: DeckId, is_new: bool) {
        let Some(written) = &self.written else { return };
        let (heard, meant, other) = (self.follower(), written.follower(), id.other() as usize);
        // Whether the other deck follows is up to the hand that made it, until this one has a new track.
        if is_new || [heard, meant].contains(&Some(id)) {
            self.sync = written.sync.clone();
        }
        // It only followed because it was not played first, so its tempo was never set by a hand.
        if meant == Some(id) && heard == Some(id.other()) {
            self.decks[other].take_tempo(&written.decks[other]);
        }
        let position = |engine: &Self| engine.decks[other].position;
        let is_moved = position(self) != position(self.as_written());
        if let Some(sync) = self.sync.as_mut().filter(|_| is_moved) {
            sync.disturb(id);
        }
    }

    /// How fast the score goes, against how it was written: as fast as a hand has made the deck that sets
    /// the tempo, so that it stays in time with the music.
    fn rate(&self) -> f64 {
        let Some(written) = &self.written else {
            return 1.0;
        };
        let id = written.leader();
        let (heard, written) = (&self.decks[id as usize], &written.decks[id as usize]);
        let is_heard = heard.is_playing() && !heard.is_held() && !self.is_replaced(id);
        match is_heard && written.playing {
            true => heard.tempo / written.tempo,
            false => 1.0,
        }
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
            Command::HeadphoneMix(value, pace) => {
                self.headphones.mix.go(value, pace.seconds(beat));
            }
            Command::HeadphoneVolume(value, pace) => {
                self.headphones.volume.go(value, pace.seconds(beat));
            }
            Command::Later(step) => self.score.add(step),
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
            Command::Deck(id, DeckCommand::Roll(None)) => {
                let beats = self.decks[id as usize].end_roll();
                if let Some(sync) = &mut self.sync {
                    sync.went_round(id, -beats);
                }
            }
            Command::Deck(id, command) => {
                // Let go just as it comes round, a loop has come round.
                if let DeckCommand::Loop(None) = command {
                    self.go_round(id, NEARLY_ROUND);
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
                    DeckCommand::Tempo(..) | DeckCommand::Bpm(..) => {
                        self.sync.take_if(|sync| sync.follower() == id);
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
                self.decks[id as usize].apply(command, beat);
            }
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
            .map_or(USUAL_BEAT, |bpm| 60.0 / (bpm * deck.tempo))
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
                    / deck.tempo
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
