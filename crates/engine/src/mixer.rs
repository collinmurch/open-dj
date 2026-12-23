use crate::{Command, DeckCommand, DeckId, Frame, Snapshot, deck::Deck, dsp::Dial, sync::Sync};
use core::f32::consts::FRAC_PI_2;

const CHUNK: usize = 64;

pub struct Output<'a> {
    pub main: &'a mut [Frame],
    /// Headphones: monitored decks, before their faders.
    pub cue: &'a mut [Frame],
}

#[derive(Debug)]
pub struct Engine {
    decks: [Deck; 2],
    sample_rate: f64,
    crossfader: Dial,
    /// One slot, so sync cannot chain or be mutual.
    sync: Option<Sync>,
    /// Audio is always mixed in whole chunks, so the caller's block size cannot change the mix.
    main: [Frame; CHUNK],
    cue: [Frame; CHUNK],
    unread: usize,
    frames: u64,
    commands: u64,
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            decks: DeckId::ALL.map(|_| Deck::new(sample_rate)),
            sample_rate,
            crossfader: Dial::new(0.5),
            sync: None,
            main: [Frame::default(); CHUNK],
            cue: [Frame::default(); CHUNK],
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
    }

    pub fn snapshot(&self) -> Snapshot {
        let follower = self.sync.as_ref().map(Sync::follower);
        Snapshot {
            decks: DeckId::ALL.map(|id| self.decks[id as usize].snapshot(follower == Some(id))),
            crossfader: self.crossfader.value,
            easing: self.crossfader.is_easing() || self.decks.iter().any(Deck::is_easing),
            frames: self.frames,
            commands: self.commands,
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Crossfader(value) => self.crossfader.set(value.clamp(0.0, 1.0)),
            Command::EaseCrossfader(value) => self.crossfader.ease(value.clamp(0.0, 1.0)),
            Command::Deck(id, command) => {
                match command {
                    DeckCommand::ToggleSync => {
                        let following = self.sync.as_ref().map(Sync::follower) == Some(id);
                        self.sync = (!following).then(|| Sync::new(id));
                    }
                    DeckCommand::Tempo(_) | DeckCommand::EaseTempo(_) => {
                        self.sync.take_if(|sync| sync.follower() == id);
                    }
                    DeckCommand::ReleaseCue if !self.decks[id as usize].listening => {}
                    DeckCommand::Load(_)
                    | DeckCommand::TogglePlay
                    | DeckCommand::Cue
                    | DeckCommand::ReleaseCue
                    | DeckCommand::SeekSeconds(_)
                    | DeckCommand::Grab
                    | DeckCommand::Release
                    | DeckCommand::JumpBeats(_) => {
                        if let Some(sync) = &mut self.sync {
                            sync.disturb(id);
                        }
                    }
                    _ => {}
                }
                self.decks[id as usize].apply(command);
            }
        }
    }

    fn render_chunk(&mut self) {
        self.main.fill(Frame::default());
        self.cue.fill(Frame::default());
        self.unread = CHUNK;

        for deck in &mut self.decks {
            deck.bend(CHUNK);
        }
        let ends = match &mut self.sync {
            Some(sync) => sync.advance(&mut self.decks, CHUNK),
            None => self.decks.each_ref().map(|deck| deck.position_after(CHUNK)),
        };

        self.crossfader
            .advance(CHUNK as f64 / self.sample_rate, 0.0..=1.0);
        let angle = self.crossfader.value * FRAC_PI_2;
        let crossfade = [libm::cosf(angle), libm::sinf(angle)];
        for ((deck, end), gain) in self.decks.iter_mut().zip(ends).zip(crossfade) {
            deck.render(end, gain, &mut self.main, &mut self.cue);
        }
    }
}
