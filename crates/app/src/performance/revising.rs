//! Goes on as the file of a mix now says, once somebody has edited it.
//!
//! What is heard never changes by itself. Lines that are still to come are swapped for the new ones. For
//! what has been already, the mix has to go back over it: once all is silent, or when asked to.

use super::{File, Next, Performance, difference::Difference, going::Going};
use crate::{
    DjView, Mix,
    mix::{Act, Line},
    page::Page,
    rehearsal::{Load, Rehearsal, SOON_SECONDS},
};
use engine::{Command, Moment, Snapshot, Step};
use gpui::Context;
use std::sync::Arc;

/// The engine may do what it was sent for so long until it has the new lines instead.
const REWRITING_SECONDS: f64 = 0.25;

/// A mix as its file says now, beside the one being performed.
pub(crate) struct Revision {
    page: Page,
    lines: Arc<[Line]>,
    loads: Arc<[Load]>,
    difference: Difference,
}

/// How a revision can be taken in.
enum Way {
    AtOnce,
    /// The engine has the old lines from this one on, and is to forget them first.
    Rewriting(usize),
    /// From an engine that has rehearsed it as far as `lead` seconds before the line at `target`.
    Rehearsing {
        target: usize,
        lead: f64,
    },
    /// Not without being heard, or not yet.
    Offered,
}

impl Performance {
    /// How to go on as `revision` says without anybody hearing it.
    fn way_to(&self, revision: &Revision, snapshot: &Snapshot) -> Way {
        let Some(first) = revision.difference.first else {
            return Way::AtOnce;
        };
        let is_silent = snapshot.paused && snapshot.decks.iter().all(|deck| !deck.playing);
        // Wherever it is asked to go, it goes there in the mix as it is now.
        let is_free = self.is_going() || is_silent && !snapshot.strays;
        if !self.is_going() && self.is_to_come(first, revision, snapshot) {
            match self.sent <= first {
                true => Way::AtOnce,
                false => Way::Rewriting(first),
            }
        } else if let Some((target, lead)) = self.place().filter(|_| is_free) {
            Way::Rehearsing { target, lead }
        } else {
            Way::Offered
        }
    }

    /// Whether all that a revision changes is still to come, by the time that the engine knows of it.
    fn is_to_come(&self, first: usize, revision: &Revision, snapshot: &Snapshot) -> bool {
        let is_sent = self.sent > first;
        let is_far = |line, least| self.until(line).is_some_and(|seconds| seconds > least);
        if is_sent {
            // What was read for the old lines has to be read again.
            let mut loads = revision.loads.iter().filter(|load| load.line >= first);
            let mut are_read = loads.all(|load| {
                let before = revision.difference.before(load.line);
                before >= self.lines.len() || is_far(before, SOON_SECONDS)
            });
            are_read &= is_far(first, REWRITING_SECONDS);
            if !are_read || first > self.performed && !is_far(first - 1, REWRITING_SECONDS) {
                return false;
            }
        }
        if first != self.performed {
            return first > self.performed;
        }
        let least = if is_sent { REWRITING_SECONDS } else { 0.0 };
        match revision.lines.get(first).map(|line| &line.act) {
            None => true,
            Some(Act::Step(Step::Wait(Moment::Beats(beats)))) => {
                beats * snapshot.beat > snapshot.waited + least
            }
            Some(Act::Step(Step::Wait(Moment::Reaches(deck, time)))) => {
                !snapshot.strays && snapshot.deck(*deck).position + least < *time
            }
            // It would have been with the last that was performed.
            Some(_) => false,
        }
    }

    /// Goes by what the file says now, once the engine does or cannot tell the two apart.
    pub(super) fn take_in(&mut self, revision: Revision, cx: &mut Context<DjView>) {
        self.target = revision.difference.follow(self.target);
        self.next = Next::Unread;
        self.lines = revision.lines;
        self.loads = Some(revision.loads);
        if let Some(page) = &mut self.page {
            page.revise(revision.page, revision.difference.first.is_none());
        }
        if let Some(file) = &mut self.file {
            file.is_cut_short = self.performed >= self.lines.len();
            file.tell_taken_in(cx);
        }
    }

    /// Whether the user can say when the mix goes as its file says.
    pub(crate) fn has_offer(&self) -> bool {
        let is_seen_to = self.is_ready && !self.is_rewriting;
        let revision = self.file.as_ref().and_then(|file| file.revision.as_ref());
        is_seen_to && revision.is_some()
    }

    /// Whether the mix has just been made to go as its file says.
    pub(crate) fn has_taken_in(&self) -> bool {
        self.file.as_ref().is_some_and(File::is_told)
    }
}

impl DjView {
    /// Goes on as the file of the mix now says, as far as nobody can hear that. With a mistake in it, the mix
    /// goes on as it was.
    pub(super) fn revise(&mut self, mix: anyhow::Result<Mix>, cx: &mut Context<Self>) {
        let Some(mut performance) = self.performance.take() else {
            return;
        };
        let revised = self.revise_performance(&mut performance, mix, cx);
        self.performance = Some(performance);
        match revised {
            Ok(()) => self.status.clear(),
            Err(error) => self.report(error, cx),
        }
        self.advance_performance(cx);
        cx.notify();
    }

    fn revise_performance(
        &self,
        performance: &mut Performance,
        mix: anyhow::Result<Mix>,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        // Whatever it said before, it no longer does.
        if let Some(file) = &mut performance.file {
            file.forget_revision();
        }
        self.leave_revision(performance, cx);
        let mix = mix?;
        let (Some(file), Some(page)) = (&mut performance.file, &mut performance.page) else {
            return Ok(());
        };
        let new = Page::new(page.name.clone(), &mix);
        if performance.loads.is_none() {
            // The mix has yet to begin, and may as well do so as it is now.
            page.revise(new, false);
            performance.lines = mix.lines.into();
            return Ok(());
        }
        file.revision = Some(Revision {
            page: new,
            loads: Load::find_all(&mix.lines, &self.music.list.items)?,
            difference: Difference::between(&performance.lines, &mix.lines),
            lines: mix.lines.into(),
        });
        Ok(())
    }

    /// Goes nowhere for the sake of a revision that is no more. Where a hand wants to go, it still does.
    fn leave_revision(&self, performance: &mut Performance, cx: &mut Context<Self>) {
        match performance.going.take() {
            Some(Going {
                revision: Some(_),
                lead,
                ..
            }) => {
                if let Some(lead) = lead {
                    self.go_to(performance, performance.target, lead, cx);
                }
            }
            going => performance.going = going,
        }
    }

    /// Goes back over the mix as its file says it, to where it is now. What is playing goes on until then.
    pub(crate) fn load_changes(&mut self, cx: &mut Context<Self>) {
        if let Some(mut performance) = self.performance.take() {
            // Until it is known when everything happens, somewhat before the next line is as near as it gets.
            let last = performance.lines.len().saturating_sub(1);
            let place = (performance.marked().min(last), self.lead());
            let (target, lead) = performance.place().unwrap_or(place);
            self.rehearse_revision(&mut performance, target, lead, cx);
            self.performance = Some(performance);
        }
    }

    fn rehearse_revision(
        &self,
        performance: &mut Performance,
        target: usize,
        lead: f64,
        cx: &mut Context<Self>,
    ) {
        let file = performance.file.as_mut();
        let Some(revision) = file.and_then(|file| file.revision.take()) else {
            return;
        };
        let rehearsal = Rehearsal::new(revision.lines.clone(), revision.loads.clone());
        let target = revision.difference.follow(target);
        performance.going = Some(Going {
            lead: performance.going.take().and_then(|going| going.lead),
            revision: Some(revision),
            _task: self.rehearse(rehearsal, target, lead, None, cx),
        });
        cx.notify();
    }

    /// Goes as a revision says as soon as nobody can hear that. Returns whether the engine has yet to hear
    /// of it.
    pub(super) fn see_to_revision(
        &mut self,
        performance: &mut Performance,
        cx: &mut Context<Self>,
    ) -> bool {
        let file = performance.file.as_ref();
        let Some(revision) = file.and_then(|file| file.revision.as_ref()) else {
            return false;
        };
        match performance.way_to(revision, &self.snapshot) {
            Way::AtOnce => {
                let file = performance.file.as_mut();
                if let Some(revision) = file.and_then(|file| file.revision.take()) {
                    performance.take_in(revision, cx);
                }
                cx.notify();
            }
            Way::Rewriting(first) => {
                self.send(Command::Rewrite(first as u64), cx);
                (performance.is_rewriting, performance.is_ready) = (true, false);
                return true;
            }
            Way::Rehearsing { target, lead } => {
                self.rehearse_revision(performance, target, lead, cx);
            }
            Way::Offered => {}
        }
        false
    }
}
