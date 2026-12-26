use crate::{DeckId, deck::Deck};

/// Keeps one deck on the other's beats. The follower's position is computed from the leader's,
/// never corrected towards it, so it cannot drift.
#[derive(Clone, Debug)]
pub struct Sync {
    follower: DeckId,
    lock: Option<Lock>,
    /// The deck the user moved last. It gives way when the beats are next lined up, so the one
    /// the audience is hearing never jumps.
    moved: DeckId,
}

/// follower beat = leader beat * octave + lead
#[derive(Clone, Copy, Debug)]
struct Lock {
    octave: f64,
    lead: f64,
}

/// Follower beats per leader beat, so 87 BPM meets 174 without playing at double speed.
pub fn octave(leader_bpm: f64, follower_bpm: f64) -> f64 {
    libm::exp2(libm::round(libm::log2(follower_bpm / leader_bpm)))
}

impl Sync {
    pub fn new(follower: DeckId) -> Self {
        Self {
            follower,
            lock: None,
            moved: follower,
        }
    }

    pub fn follower(&self) -> DeckId {
        self.follower
    }

    /// The user moved or stopped `deck`, so the beats must be lined up again.
    pub fn disturb(&mut self, deck: DeckId) {
        self.lock = None;
        self.moved = deck;
    }

    /// A loop on `deck` went back by this many beats, or a roll forward if negative, which is not a
    /// change of place in the music.
    pub fn went_round(&mut self, deck: DeckId, beats: f64) {
        if let Some(lock) = &mut self.lock {
            lock.lead += match deck == self.follower {
                true => -beats,
                false => beats * lock.octave,
            };
        }
    }

    /// Where each playhead must be after `count` output frames.
    pub fn advance(&mut self, decks: &mut [Deck; 2], count: usize) -> [f64; 2] {
        let leader = self.follower.other();
        if decks[self.follower as usize].playing && !decks[leader as usize].playing {
            self.follower = leader;
            self.disturb(leader);
        }
        self.follow(decks, count)
            .unwrap_or_else(|| decks.each_ref().map(|deck| deck.position_after(count)))
    }

    /// `None` while the decks move independently.
    fn follow(&mut self, decks: &mut [Deck; 2], count: usize) -> Option<[f64; 2]> {
        let [a, b] = decks;
        let (follower, leader) = match self.follower {
            DeckId::A => (a, b),
            DeckId::B => (b, a),
        };
        let native = follower.native_bpm()?;
        let leader_bpm = leader.native_bpm()? * leader.tempo;
        if follower.is_held() || leader.is_held() {
            return None;
        }
        if !follower.playing {
            follower.tempo = leader_bpm * octave(leader_bpm, native) / native;
            return None;
        }

        let lock = match self.lock {
            Some(lock) => lock,
            None => {
                let octave = octave(leader_bpm, native);
                let (from, to) = (leader.beat()? * octave, follower.beat()?);
                let lead = libm::round(to - from);
                if self.moved == self.follower {
                    let target = follower.grid()?.frame_at(from + lead);
                    follower.jump(target);
                } else {
                    let target = leader.grid()?.frame_at((to - lead) / octave);
                    leader.jump(target);
                }
                Lock { octave, lead }
            }
        };

        let leader_end = leader.position_after(count);
        let from = leader.beat()? * lock.octave;
        let to = leader.grid()?.beat_at(leader_end) * lock.octave;
        let unbent = follower.grid()?.frame_at(to + lock.lead);
        follower.tempo = (unbent - follower.position) / follower.source_frames(count);
        let lead = lock.lead + (to - from) * follower.nudge;
        self.lock = Some(Lock { lead, ..lock });
        let follower_end = follower.grid()?.frame_at(to + lead);
        Some(match self.follower {
            DeckId::A => [follower_end, leader_end],
            DeckId::B => [leader_end, follower_end],
        })
    }
}
