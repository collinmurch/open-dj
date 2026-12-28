//! Switches from one engine to another without a click, and without freeing the old one.

use super::{CHUNK, Engine};
use crate::{Command, deck::Deck};
use alloc::boxed::Box;
use core::mem;

/// Crossfade when switching engines: too short to notice, long enough not to click.
const CHANGE_SECONDS: f64 = 0.02;

impl Engine {
    /// Engines that this one replaced. Take them after rendering, and free them off the audio
    /// thread.
    pub fn take_left(&mut self) -> Option<Box<Engine>> {
        self.left.take()
    }

    pub(super) fn become_other(&mut self, mut other: Box<Self>) {
        if other.sample_rate != self.sample_rate {
            other.set_sample_rate(self.sample_rate);
        }
        (other.frames, other.commands) = (self.frames, self.commands);
        mem::swap(self, &mut *other);
        // Finish what is already mixed.
        mem::swap(&mut self.main, &mut other.main);
        mem::swap(&mut self.cue, &mut other.cue);
        self.unread = other.unread;
        for (deck, before) in self.decks.iter_mut().zip(&other.decks) {
            deck.channel.keep_monitor(&before.channel);
        }
        self.headphones = other.headphones.clone();
        // An engine still fading out goes with the one that replaced it.
        let is_held = other.score.is_held;
        self.leaving = Some((other, 1.0));
        if is_held {
            self.apply(Command::Pause);
            self.decks.iter_mut().for_each(Deck::silence);
        }
    }

    /// Queues a finished engine for `take_left`, with any already waiting.
    pub(super) fn leave(&mut self, mut engine: Box<Self>) {
        let mut last = &mut engine;
        while last.left.is_some() {
            last = last.left.as_mut().unwrap();
        }
        last.left = self.left.take();
        self.left = Some(engine);
    }

    /// Fades out the replaced engine under the chunk just mixed.
    pub(super) fn fade_from_other(&mut self) {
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
}
