//! Goes on as the file of a mix now says, once somebody has edited it.
//!
//! What is heard never changes by itself. Lines that are still to come are swapped for the new ones. For
//! what has been already, the mix has to go back over it: at once if all is silent, or else when asked to.

use super::{File, Next, Performance, going::Going};
use crate::{
    DjView, Mix,
    mix::{Act, Line},
    page::Page,
    rehearsal::{Load, Rehearsal},
};
use engine::{Command, Moment, Snapshot, Step};
use gpui::Context;
use std::sync::Arc;

/// A mix as its file says now, beside the one being performed.
pub(crate) struct Revision {
    page: Page,
    lines: Arc<[Line]>,
    loads: Arc<[Load]>,
    difference: Difference,
    /// Nobody has seen yet how the mix can go so. After that, it is on its way there, or up to the user.
    is_new: bool,
}

/// Which lines of a mix have changed: those from `first` until where the ends of both are the same.
#[derive(Clone, Copy, Debug)]
struct Difference {
    first: usize,
    before: usize,
    after: usize,
}

impl Difference {
    fn between(before: &[Line], after: &[Line]) -> Self {
        let same = |(one, other): &(&Line, &Line)| one.does_as(other);
        let first = before.iter().zip(after).take_while(same).count();
        let ends = before[first..]
            .iter()
            .rev()
            .zip(after[first..].iter().rev());
        let end = ends.take_while(same).count();
        Self {
            first,
            before: before.len() - end,
            after: after.len() - end,
        }
    }

    /// Whether only what is there to be read has changed, if anything.
    fn is_none(&self) -> bool {
        (self.before, self.after) == (self.first, self.first)
    }

    /// Where a line is now, or else the nearest to where it was.
    fn follow(&self, line: usize) -> usize {
        match line < self.before {
            true => line.min(self.after),
            false => line - self.before + self.after,
        }
    }
}

/// How a revision can be taken in.
enum Way {
    AtOnce,
    /// The engine has some of the old lines, and is to forget them first.
    Rewriting,
    /// From an engine that has rehearsed it.
    Rehearsing,
    /// Not without being heard.
    Offered,
}

impl Performance {
    /// How to go on as `revision` says without anybody hearing it.
    fn way_to(&self, revision: &Revision, snapshot: &Snapshot) -> Way {
        let first = revision.difference.first;
        let is_silent = snapshot.paused && snapshot.decks.iter().all(|deck| !deck.playing);
        if revision.difference.is_none() && !self.is_going_to_revision() {
            Way::AtOnce
        } else if !self.is_going() && self.is_to_come(first, revision.lines.get(first), snapshot) {
            match self.sent <= first {
                true => Way::AtOnce,
                false => Way::Rewriting,
            }
        } else if self.is_going() || is_silent && !snapshot.strays {
            Way::Rehearsing
        } else {
            Way::Offered
        }
    }

    /// Whether the moment of a line is still to come if `new` is put there.
    fn is_to_come(&self, line: usize, new: Option<&Line>, snapshot: &Snapshot) -> bool {
        if line != self.performed {
            return line > self.performed;
        }
        match new.map(|line| &line.act) {
            None => true,
            Some(Act::Step(Step::Wait(Moment::Beats(beats)))) => {
                beats * snapshot.beat > snapshot.waited
            }
            Some(Act::Step(Step::Wait(Moment::Reaches(deck, time)))) => {
                !snapshot.strays && snapshot.deck(*deck).position < *time
            }
            // It would have been with the last that was performed.
            Some(_) => false,
        }
    }

    /// Goes by what the file says now, once the engine does or cannot tell the two apart.
    pub(super) fn take_in(&mut self, cx: &mut Context<DjView>) {
        let Some(file) = &mut self.file else { return };
        let Some(revision) = file.revision.take() else {
            return;
        };
        file.tell_taken_in(cx);
        let is_same = revision.difference.is_none();
        self.target = revision.difference.follow(self.target);
        self.next = Next::Unread;
        self.lines = revision.lines;
        self.loads = Some(revision.loads);
        if let Some(page) = &mut self.page {
            page.revise(revision.page, is_same);
        }
    }

    /// Whether the user can say when the mix goes as its file says.
    pub(crate) fn has_offer(&self) -> bool {
        let revision = self.file.as_ref().and_then(|file| file.revision.as_ref());
        revision.is_some_and(|revision| !revision.is_new) && !self.is_going_to_revision()
    }

    fn is_going_to_revision(&self) -> bool {
        self.going.as_ref().is_some_and(|going| going.is_revised)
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
        let Some(performance) = &mut self.performance else {
            return;
        };
        let (Some(file), Some(page)) = (&mut performance.file, &mut performance.page) else {
            return;
        };
        if performance.loads.is_none()
            && let Ok(mix) = &mix
        {
            // The mix has yet to begin, and may as well do so as it is now.
            page.revise(Page::new(page.name.clone(), mix), false);
            performance.lines = mix.lines.clone().into();
            return;
        }
        // Whatever it said before, it no longer does.
        file.forget_revision();
        let entries = &self.music.list.items;
        let read = mix.and_then(|mix| Ok((Load::find_all(&mix.lines, entries)?, mix)));
        let (loads, mix) = match read {
            Ok(read) => read,
            Err(error) => {
                self.go_as_before(cx);
                return self.report(error, cx);
            }
        };
        file.revision = Some(Revision {
            page: Page::new(page.name.clone(), &mix),
            difference: Difference::between(&performance.lines, &mix.lines),
            lines: mix.lines.into(),
            loads,
            is_new: true,
        });
        self.status.clear();
        self.advance_performance(cx);
        cx.notify();
    }

    /// The way to a revision that is no more leads to the same place in the mix as it was.
    fn go_as_before(&mut self, cx: &mut Context<Self>) {
        if let Some(mut performance) = self.performance.take() {
            if performance.is_going_to_revision() {
                let target = performance.target;
                self.go_to(&mut performance, target, cx);
            }
            self.performance = Some(performance);
        }
    }

    /// Goes back over the mix as its file says it, to where it is now. What is playing goes on until then.
    pub(crate) fn load_changes(&mut self, cx: &mut Context<Self>) {
        if let Some(mut performance) = self.performance.take() {
            self.rehearse_revision(&mut performance, cx);
            self.performance = Some(performance);
        }
    }

    fn rehearse_revision(&self, performance: &mut Performance, cx: &mut Context<Self>) {
        let file = performance.file.as_ref();
        let Some(revision) = file.and_then(|file| file.revision.as_ref()) else {
            return;
        };
        let rehearsal = Rehearsal::new(revision.lines.clone(), revision.loads.clone());
        let target = revision.difference.follow(performance.marked());
        let lead = performance.until_marked().unwrap_or(self.lead());
        performance.target = performance.marked();
        performance.going = Some(Going {
            is_revised: true,
            _task: self.rehearse(rehearsal, target, lead, None, cx),
        });
        cx.notify();
    }

    /// Finds out how to go as a new revision says, and does if nobody can hear that. Returns whether the
    /// engine has yet to hear of it.
    pub(super) fn see_to_revision(
        &mut self,
        performance: &mut Performance,
        cx: &mut Context<Self>,
    ) -> bool {
        let file = performance.file.as_ref();
        let revision = file.and_then(|file| file.revision.as_ref());
        let Some(revision) = revision.filter(|revision| revision.is_new) else {
            return false;
        };
        let way = performance.way_to(revision, &self.snapshot);
        let first = revision.difference.first as u64;
        match way {
            Way::AtOnce => performance.take_in(cx),
            Way::Rewriting => {
                self.send(Command::Rewrite(first), cx);
                (performance.is_rewriting, performance.is_ready) = (true, false);
                return true;
            }
            Way::Rehearsing | Way::Offered => {
                let file = performance.file.as_mut();
                if let Some(revision) = file.and_then(|file| file.revision.as_mut()) {
                    revision.is_new = false;
                }
                if matches!(way, Way::Rehearsing) {
                    self.rehearse_revision(performance, cx);
                }
            }
        }
        cx.notify();
        false
    }
}
