//! Keeps the next few lines in the engine and follows what has been heard.

use super::{LEAST_SHOWN, Next, Performance, Phase, Score};
use crate::{mix::Act, plan::Load, rehearsal::AHEAD};
use engine::{Command, DeckCommand, Pace, Snapshot, Step};
use std::{
    mem,
    time::{Duration, Instant},
};

impl Performance {
    /// The next load, unless one already sent is still pending. One track ahead is enough, and each
    /// takes a lot of memory.
    pub(super) fn next_load(&self) -> Option<&Load> {
        if !matches!(self.next, Next::Unread) || self.sent - self.performed >= AHEAD {
            return None;
        }
        let Score::Resolved(plan, _) = &self.score else {
            return None;
        };
        let loads = &plan.loads;
        loads
            .get(loads.partition_point(|load| load.line < self.performed))
            .filter(|load| load.line == self.sent)
    }

    pub(super) fn queue(&mut self, remote: &mut host::Remote) -> anyhow::Result<bool> {
        let before = self.sent;
        while self.sent - self.performed < AHEAD {
            let Some(line) = self.score.lines().get(self.sent) else {
                break;
            };
            let step = match &line.act {
                Act::Step(step) => step.clone(),
                Act::Say(_) | Act::Block(..) => Step::Event,
                Act::Load(deck, _) => {
                    let Next::Read(track) = &self.next else { break };
                    Step::Deck(*deck, DeckCommand::Load(track.clone()))
                }
            };
            match remote.send(Command::Later(step)) {
                Ok(()) => self.sent += 1,
                Err(host::SendError::Full) => break,
                Err(error) => return Err(error.into()),
            }
            if matches!(line.act, Act::Load(..)) {
                self.next = Next::Unread;
            }
        }
        Ok(self.sent != before)
    }

    pub(super) fn observe(&mut self, snapshot: &Snapshot, now: Instant) -> bool {
        let since = now - mem::replace(&mut self.seen, now);
        if snapshot.paused {
            // Moves have as far to go as before.
            for (_, until) in &mut self.shown {
                *until += since;
            }
        }
        let Score::Resolved(_, phase) = &mut self.score else {
            return false;
        };
        if mem::replace(phase, Phase::Ready) == Phase::Rewriting {
            self.sent = snapshot.performed as usize + snapshot.to_perform;
            self.next = Next::Unread;
        }
        let before = self.performed;
        self.performed = (snapshot.performed as usize).min(self.sent);
        self.waited = snapshot.waited;
        for index in before..self.performed {
            let line = &self.score.lines()[index];
            if let Some(deck) = line.act.deck() {
                let is_replaced = &mut self.replaced[deck as usize];
                *is_replaced &= !matches!(line.act, Act::Load(..));
                if *is_replaced {
                    self.skipped.insert(index);
                }
            }
            for control in line.shows.iter().copied() {
                let lasts = match line.pace {
                    Pace::Gentle => 0.0,
                    Pace::Seconds(seconds) => seconds,
                    Pace::Beats(beats) => beats * snapshot.beat,
                };
                let lasts = Duration::from_secs_f64(lasts.min(3_600.0)).max(LEAST_SHOWN);
                self.shown.retain(|(shown, _)| *shown != control);
                self.shown.push((control, now + lasts));
            }
        }
        self.shown.retain(|(_, until)| *until > now);
        self.replaced = snapshot.decks.map(|deck| deck.replaced);
        self.performed > before
    }
}
