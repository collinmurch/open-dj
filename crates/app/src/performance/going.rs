//! Goes to any line of a mix, using an engine that has rehearsed that far.

use super::{Next, Performance};
use crate::{DjView, rehearsal::Rehearsal};
use engine::{Command, Engine};
use gpui::Context;
use std::mem;

impl DjView {
    /// Goes to just before a line, or the next one that does anything. Resumes from there if
    /// anything is playing, even a deck started by hand, which continues until that is ready.
    pub(crate) fn go_to_line(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(mut performance) = self.performance.take() else {
            return;
        };
        let rows = performance.lines.iter().map(|line| line.row);
        let row = rows.clone().filter(|row| row + 1 >= number).min();
        // For a repeated line, its first time.
        if let Some(target) = rows.clone().position(|other| Some(other) == row) {
            let mut decks = self.snapshot.decks.iter();
            let is_heard = decks.any(|deck| deck.playing && !deck.listening);
            performance.plays_there |=
                self.snapshot.paused && is_heard && !performance.is_opening();
            self.go_to(&mut performance, target, cx);
        }
        self.performance = Some(performance);
    }

    /// Plays the mix from the line last gone to. Stays silent on the way there.
    pub(crate) fn play_from_there(&mut self, cx: &mut Context<Self>) {
        let is_paused = self.is_performance_paused();
        self.open_paused(false);
        match &mut self.performance {
            Some(performance) if performance.is_going() => performance.plays_there = is_paused,
            Some(_) if is_paused => self.send(Command::Resume, cx),
            _ => {}
        }
    }

    pub(super) fn go_to(
        &self,
        performance: &mut Performance,
        target: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(loads) = &performance.loads else {
            return;
        };
        let rehearsal = Rehearsal::new(performance.lines.clone(), loads.clone());
        let page = performance.page.as_ref();
        let timeline = page.and_then(|page| page.timeline.clone());
        let settings = self.settings.clone().unwrap_or_default();
        let lead = f64::from(settings.mixes.lead_time);
        let going = cx.spawn(async move |view, cx| {
            let ready = rehearsal.go_to(target, lead, timeline, &view, cx).await;
            view.update(cx, |view, cx| {
                if let Some(performance) = &mut view.performance {
                    performance.going = None;
                }
                match ready {
                    Ok(engine) => view.go_on_from(engine, cx),
                    Err(error) => {
                        view.stay_there(cx);
                        view.report(error, cx);
                    }
                }
            })
            .ok();
        });
        performance.target = target;
        performance.going = Some(going);
        cx.notify();
    }

    /// That line cannot be reached. If the start cannot be either, there is no mix.
    fn stay_there(&mut self, cx: &mut Context<Self>) {
        let Some(performance) = &mut self.performance else {
            return;
        };
        performance.target = 0;
        performance.plays_there = false;
        if performance.sent == 0 {
            self.put_mix_away(cx);
        }
    }

    /// Switches to an engine that has rehearsed.
    fn go_on_from(&mut self, engine: Engine, cx: &mut Context<Self>) {
        let Some(performance) = &mut self.performance else {
            return;
        };
        let (is_opening, opens_paused) = (performance.sent == 0, performance.opens_paused);
        let plays_there = mem::take(&mut performance.plays_there);
        let snapshot = engine.snapshot();
        performance.performed = snapshot.performed as usize;
        performance.waited = snapshot.waited;
        performance.sent = performance.performed + snapshot.to_perform;
        performance.is_ready = false;
        performance.next = Next::Unread;
        performance.shown.clear();
        performance.skipped.clear();
        performance.replaced = [false; 2];
        if is_opening {
            // The pause was of what was there before, not of the mix.
            self.send(Command::DropScore, cx);
        }
        self.send(Command::Become(Box::new(engine)), cx);
        if is_opening && opens_paused {
            self.send(Command::Pause, cx);
        } else if plays_there {
            self.send(Command::Resume, cx);
        }
    }
}
