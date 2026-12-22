use crate::{Command, DeckCommand, DeckId, Frame, Snapshot, deck::Deck};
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
    crossfader: f32,
    /// The deck following the other's beats. One slot, so sync cannot chain or be mutual.
    follower: Option<DeckId>,
    /// How many beats the follower is ahead of the leader, while both play.
    lock: Option<f64>,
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
            crossfader: 0.5,
            follower: None,
            lock: None,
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

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            decks: DeckId::ALL
                .map(|id| self.decks[id as usize].snapshot(self.follower == Some(id))),
            crossfader: self.crossfader,
            frames: self.frames,
            commands: self.commands,
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Crossfader(value) => self.crossfader = value.clamp(0.0, 1.0),
            Command::Deck(id, command) => {
                match command {
                    DeckCommand::ToggleSync => {
                        self.follower = (self.follower != Some(id)).then_some(id);
                        self.lock = None;
                    }
                    DeckCommand::Load(_)
                    | DeckCommand::TogglePlay
                    | DeckCommand::Cue
                    | DeckCommand::SeekSeconds(_)
                    | DeckCommand::JumpBeats(_) => self.lock = None,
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

        let mut ends = [0, 1].map(|index| {
            let deck = &self.decks[index];
            let speed = deck.tempo * (1.0 + deck.nudge);
            let moving = if deck.playing { speed } else { 0.0 };
            deck.position + deck.source_frames(CHUNK) * moving
        });
        if let Some(follower) = self.follower
            && let Some(end) = self.follow(follower, ends[follower.other() as usize])
        {
            ends[follower as usize] = end;
        }

        let angle = self.crossfader * FRAC_PI_2;
        let crossfade = [libm::cosf(angle), libm::sinf(angle)];
        for ((deck, end), gain) in self.decks.iter_mut().zip(ends).zip(crossfade) {
            deck.render(end, gain, &mut self.main, &mut self.cue);
        }
    }

    /// Where the follower must be when the leader reaches `leader_end`.
    fn follow(&mut self, follower: DeckId, leader_end: f64) -> Option<f64> {
        let [a, b] = &mut self.decks;
        let (follower, leader) = match follower {
            DeckId::A => (a, b),
            DeckId::B => (b, a),
        };
        let track = follower.track.clone()?;
        let grid = track.grid.as_ref()?;
        let leader_grid = leader.track.as_ref()?.grid.as_ref()?;
        if !(follower.playing && leader.playing) {
            self.lock = None;
            return None;
        }

        let leader_beat = leader_grid.beat_at(leader.position);
        let advance = leader_grid.beat_at(leader_end) - leader_beat;
        let lead = match self.lock {
            Some(lead) => lead,
            None => {
                let lead = libm::round(grid.beat_at(follower.position) - leader_beat);
                follower.jump(grid.frame_at(leader_beat + lead));
                lead
            }
        };
        let end = grid.frame_at(leader_beat + advance + lead);
        follower.tempo = (end - follower.position) / follower.source_frames(CHUNK);
        let lead = lead + advance * follower.nudge;
        self.lock = Some(lead);
        Some(grid.frame_at(leader_beat + advance + lead))
    }
}
