//! The mix as written, kept beside what is heard once hands change it.

use super::Engine;
use crate::{Command, DeckCommand, DeckId};
use alloc::boxed::Box;

/// Tempos closer than this display the same.
const SAME_TEMPO: f64 = 2e-4;

impl Engine {
    /// From now on, hands change only what is heard. Call before any have.
    pub(crate) fn keep_as_written(&mut self) {
        let mut written = self.outline();
        for (deck, heard) in written.decks.iter_mut().zip(&self.decks) {
            deck.track = heard.track.clone();
        }
        self.written = Some(Box::new(written));
    }

    /// The engine as the score alone would have it.
    pub(super) fn as_written(&self) -> &Self {
        self.written.as_deref().unwrap_or(self)
    }

    /// Whether a hand has replaced the score's track on this deck.
    pub(super) fn is_replaced(&self, id: DeckId) -> bool {
        let track = |engine: &Self| engine.decks[id as usize].track_id();
        track(self) != track(self.as_written())
    }

    /// Whether hands have changed anything.
    pub(super) fn strays(&self) -> bool {
        let Some(written) = &self.written else {
            return false;
        };
        let follower = self.follower();
        let is_as_written = |id: DeckId| {
            let (deck, written) = (&self.decks[id as usize], &written.decks[id as usize]);
            // A follower has no tempo of its own.
            let is_at_tempo =
                follower == Some(id) || (deck.tempo.now - written.tempo.now).abs() < SAME_TEMPO;
            is_at_tempo && deck.is_in_place(written) && deck.is_set_like(written)
        };
        follower != written.follower()
            || !self.crossfader.is_like(&written.crossfader)
            || !DeckId::ALL.into_iter().all(is_as_written)
    }

    /// Undoes everything hands have changed.
    pub(super) fn restore(&mut self) {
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

    /// Performs a command from the score, overriding hands. A deck whose track was replaced ignores
    /// the score until its next load.
    pub(super) fn follow(&mut self, command: Command) {
        let beat = self.as_written().beat();
        // A move lasts the same number of beats at whatever tempo a hand has set.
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

    /// Restores the written sync for a deck that is back in place. If a hand has moved the other
    /// deck, this one lines up with it.
    fn take_sync(&mut self, id: DeckId, is_new: bool) {
        let Some(written) = &self.written else { return };
        let (heard, meant, other) = (self.follower(), written.follower(), id.other() as usize);
        // If a hand made the other deck follow, that stands until this deck gets a new track.
        if is_new || [heard, meant].contains(&Some(id)) {
            self.sync = written.sync.clone();
        }
        // It followed only because it was not played first, so no hand set its tempo.
        if meant == Some(id) && heard == Some(id.other()) {
            self.decks[other].tempo = written.decks[other].tempo;
        }
        let position = |engine: &Self| engine.decks[other].position;
        let is_moved = position(self) != position(self.as_written());
        if let Some(sync) = self.sync.as_mut().filter(|_| is_moved) {
            sync.disturb(id);
        }
    }

    /// Speed of the score relative to how it was written, so that it keeps time when a hand changes
    /// the tempo.
    pub(super) fn rate(&self) -> f64 {
        let Some(written) = &self.written else {
            return 1.0;
        };
        let id = written.leader();
        let (heard, written) = (&self.decks[id as usize], &written.decks[id as usize]);
        let is_heard = heard.is_playing() && !heard.is_held() && !self.is_replaced(id);
        match is_heard && written.playing {
            true => heard.tempo.now / written.tempo.now,
            false => 1.0,
        }
    }
}
