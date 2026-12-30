//! Goes to any line of a mix, using an engine that has rehearsed that far.

use super::{Next, Performance, Phase, Score, notifications::changes_loaded, revising::Revision};
use crate::{DjView, rehearsal::Rehearsal};
use engine::{Command, Engine, Timeline};
use gpui::{Context, Task};
use std::{mem, sync::Arc};

/// Finding the way to a line.
pub(super) struct Going {
    /// Seconds before the target to continue from. `None` if the user asked for no line, and this only applies an
    /// edit.
    pub(super) lead: Option<f64>,
    /// The version of the mix to continue with, if not the current one.
    pub(super) revision: Option<Revision>,
    /// Kept with the edit until all its commands fit in the audio queue.
    pub(super) ready: Option<Box<Engine>>,
    pub(super) _task: Task<()>,
}

impl DjView {
    /// Goes to just before a line, or the next one that does anything. Resumes from there if
    /// anything is playing, even a deck started by hand, which continues until that is ready.
    pub(crate) fn go_to_line(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(mut performance) = self.performance.take() else {
            return;
        };
        let rows = performance.score.lines().iter().map(|line| line.row);
        let row = rows.clone().filter(|row| row + 1 >= number).min();
        // For a repeated line, its first time.
        if let Some(target) = rows.clone().position(|other| Some(other) == row) {
            let mut decks = self.snapshot.decks.iter();
            let is_heard = decks.any(|deck| deck.playing && !deck.listening);
            performance.plays_there |=
                self.snapshot.paused && is_heard && !performance.is_opening();
            self.go_to(&mut performance, target, self.lead(), cx);
        }
        self.performance = Some(performance);
    }

    /// Plays the mix from the line last gone to. Stays silent on the way there.
    pub(crate) fn play_from_there(&mut self, cx: &mut Context<Self>) {
        let is_paused = self.is_performance_paused();
        self.open_paused(false);
        match &mut self.performance {
            Some(performance) if performance.is_elsewhere() => performance.plays_there = is_paused,
            Some(_) if is_paused => self.send(Command::Resume, cx),
            _ => {}
        }
    }

    pub(super) fn go_to(
        &self,
        performance: &mut Performance,
        target: usize,
        lead: f64,
        cx: &mut Context<Self>,
    ) {
        let Score::Resolved(plan, _) = &performance.score else {
            return;
        };
        let rehearsal = Rehearsal::new(plan.clone());
        let page = performance.page.as_ref();
        let timeline = page.and_then(|page| page.timeline.clone());
        performance.target = target;
        performance.going = Some(Going {
            lead: Some(lead),
            revision: None,
            ready: None,
            _task: self.rehearse(rehearsal, target, lead, timeline, cx),
        });
        cx.notify();
    }

    /// How many seconds before a line to go on from, as the user has set it.
    pub(super) fn lead(&self) -> f64 {
        let settings = self.settings.clone().unwrap_or_default();
        f64::from(settings.mixes.lead_time)
    }

    /// Goes on from `lead` seconds before the line at `target` once the way there is found.
    pub(super) fn rehearse(
        &self,
        rehearsal: Rehearsal,
        target: usize,
        lead: f64,
        timeline: Option<Arc<Timeline>>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |view, cx| {
            let ready = rehearsal.go_to(target, lead, timeline, &view, cx).await;
            view.update(cx, |view, cx| match ready {
                Ok(engine) => {
                    if let Some(going) = view.performance.as_mut().and_then(|p| p.going.as_mut()) {
                        going.ready = Some(Box::new(engine));
                        view.try_rehearsal(cx);
                    }
                }
                Err(error) => {
                    view.stay_there(cx);
                    view.report(error, cx);
                }
            })
            .ok();
        })
    }

    /// That line cannot be reached. If the start cannot be either, there is no mix.
    fn stay_there(&mut self, cx: &mut Context<Self>) {
        let Some(performance) = &mut self.performance else {
            return;
        };
        performance.going = None;
        performance.target = 0;
        performance.plays_there = false;
        if performance.sent == 0 {
            self.put_mix_away(cx);
        }
    }

    /// Switches to an engine that has rehearsed.
    pub(super) fn try_rehearsal(&mut self, cx: &mut Context<Self>) {
        let Some(performance) = &mut self.performance else {
            return;
        };
        let Some(going) = &mut performance.going else {
            return;
        };
        let Some(engine) = going.ready.take() else {
            return;
        };
        let opening = performance.sent == 0;
        let pause = opening && performance.opens_paused;
        let count = 1 + usize::from(opening) + usize::from(pause || performance.plays_there);
        if let Err(error) = self.remote.check_room(count) {
            if error == host::SendError::Full {
                going.ready = Some(engine);
                return;
            }
            self.stay_there(cx);
            self.report(error, cx);
            return;
        }
        let revision = performance.going.take().and_then(|going| going.revision);
        let plays_there = mem::take(&mut performance.plays_there);
        let snapshot = engine.snapshot();
        performance.performed = snapshot.performed as usize;
        performance.waited = snapshot.waited;
        performance.sent = performance.performed + snapshot.to_perform;
        if let Score::Resolved(_, phase) = &mut performance.score {
            *phase = Phase::Starting;
        }
        performance.next = Next::Unread;
        performance.shown.clear();
        performance.skipped.clear();
        performance.replaced = [false; 2];
        if let Some(revision) = revision {
            performance.take_in(revision);
            self.notify(changes_loaded(), cx);
        }
        if opening {
            // The pause was of what was there before, not of the mix.
            self.send(Command::DropScore, cx);
        }
        self.send(Command::Become(engine), cx);
        if pause {
            self.send(Command::Pause, cx);
        } else if plays_there {
            self.send(Command::Resume, cx);
        }
    }
}
