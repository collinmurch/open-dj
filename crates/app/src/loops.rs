//! How long the loop of each deck is.

use crate::{Control, DeckControl, DjView};
use engine::{DeckCommand, DeckId, range};
use gpui::Context;

const USUAL_BEATS: f64 = 4.0;

#[derive(Debug)]
pub(crate) struct Loops {
    /// How many beats each deck's next loop goes round.
    next: [f64; 2],
    /// Each deck's roll, while its key is down.
    rolls: [Option<f64>; 2],
}

impl Default for Loops {
    fn default() -> Self {
        Self {
            next: [USUAL_BEATS; 2],
            rolls: [None; 2],
        }
    }
}

impl DjView {
    /// How many beats a deck goes round, or would.
    pub fn loop_beats(&self, id: DeckId) -> f64 {
        let looping = self.snapshot.deck(id).looping;
        looping.map_or(self.loops.next[id as usize], |looping| looping.beats)
    }

    pub(crate) fn toggle_loop(&mut self, id: DeckId, cx: &mut Context<Self>) {
        let looping = self.snapshot.deck(id).looping.is_some();
        let beats = (!looping).then_some(self.loops.next[id as usize]);
        self.send_deck(id, DeckCommand::Loop(beats), cx);
    }

    pub(crate) fn roll(&mut self, id: DeckId, beats: f64, cx: &mut Context<Self>) {
        self.loops.rolls[id as usize] = Some(beats);
        self.send_deck(id, DeckCommand::Roll(Some(beats)), cx);
    }

    pub(crate) fn end_roll(&mut self, id: DeckId, cx: &mut Context<Self>) {
        self.loops.rolls[id as usize] = None;
        self.send_deck(id, DeckCommand::Roll(None), cx);
    }

    /// Makes what a deck goes round so many times as long, from where it starts, or if it is not going
    /// round anything, what it will. A roll's length is not kept.
    pub(crate) fn resize_loop(&mut self, id: DeckId, times: f64, cx: &mut Context<Self>) {
        let resized = |beats: f64| (beats * times).clamp(*range::LOOP.start(), *range::LOOP.end());
        if let Some(beats) = self.loops.rolls[id as usize] {
            return self.roll(id, resized(beats), cx);
        }
        let beats = resized(self.loop_beats(id));
        self.loops.next[id as usize] = beats;
        if let Some(looping) = &mut self.snapshot.decks[id as usize].looping {
            // It may change again before the engine says that it has.
            looping.beats = beats;
            self.send_deck(id, DeckCommand::Loop(Some(beats)), cx);
        }
        cx.notify();
    }

    /// Whether the key or button of a deck's loop is held down.
    pub(crate) fn is_loop_held(&self, id: DeckId) -> bool {
        let control = Control::Deck(id, DeckControl::Loop);
        self.pointer.holds(control) || self.hands.is_riding(control)
    }
}
