//! Performs a mix: hands it to the engine slightly ahead of time, and goes to any line of it.

mod beside;
mod difference;
mod file;
mod going;
mod notifications;
mod progress;
mod revising;

use crate::{Control, DjView, mix::Line, page::Page, plan::Plan, rehearsal::Rehearsal, tabs::Tab};
use engine::{Command, Snapshot, Track};
use file::File;
use going::Going;
use gpui::{Context, Task};
use notifications::MIX_FILE;
use revising::Revision;
use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

/// How often to update while the window is not being drawn.
const TICK: Duration = Duration::from_millis(100);
/// Long enough to notice an instant change.
const LEAST_SHOWN: Duration = Duration::from_millis(1_200);

pub(crate) struct Performance {
    /// The text of the mix. `None` for a few lines given to `dj`.
    pub(crate) page: Option<Page>,
    file: Option<File>,
    score: Score,
    /// How many of `lines` the engine has.
    sent: usize,
    pub(crate) performed: usize,
    /// Seconds since the last moment that it waited for.
    waited: f64,
    next: Next,
    /// The latest version of the file, until it is applied.
    revision: Option<Revision>,
    /// An edit removed the rest of the mix. The next edit may put it back.
    is_cut_short: bool,
    /// The line last asked for, slightly after where the mix resumes.
    target: usize,
    going: Option<Going>,
    /// Paused, but to be played once there.
    plays_there: bool,
    /// Stays paused once open.
    opens_paused: bool,
    /// Decks where a hand has replaced the mix's song, when last checked.
    replaced: [bool; 2],
    /// Lines that did nothing, since their song was gone.
    skipped: HashSet<usize>,
    /// What the mix has moved lately, and until when to show it.
    shown: Vec<(Control, Instant)>,
    /// When that was last updated.
    seen: Instant,
    _ticking: Task<()>,
}

enum Score {
    Scanning(Arc<[Line]>),
    Resolved(Plan, Phase),
}

impl Score {
    fn lines(&self) -> &[Line] {
        match self {
            Self::Scanning(lines) => lines,
            Self::Resolved(plan, _) => &plan.lines,
        }
    }
}

/// Only a ready score can interpret the latest report as its own.
#[derive(PartialEq, Eq)]
enum Phase {
    Starting,
    Rewriting,
    Ready,
}

/// The track for the next line that loads one.
#[derive(Default)]
enum Next {
    #[default]
    Unread,
    Reading {
        _task: Task<()>,
    },
    Read(Arc<Track>),
}

impl Performance {
    /// The line to mark: the one asked for until it has happened, then the one waited for.
    pub(crate) fn marked(&self) -> usize {
        match self.is_elsewhere() {
            true => self.target,
            false => self.target.max(self.performed),
        }
    }

    pub(crate) fn row_now(&self) -> Option<usize> {
        Some(self.score.lines().get(self.marked())?.row)
    }

    pub(crate) fn is_going(&self) -> bool {
        self.going.is_some()
    }

    /// The mix is on its way to a line that the user asked for.
    fn is_elsewhere(&self) -> bool {
        self.going
            .as_ref()
            .is_some_and(|going| going.lead.is_some())
    }

    /// The mix's place, as a line and the seconds before it. While going to a line, that is its place. `None`
    /// until the timeline is known.
    fn place(&self) -> Option<(usize, f64)> {
        match self.going.as_ref().and_then(|going| going.lead) {
            Some(lead) => Some((self.target, lead)),
            None => Some((self.marked(), self.until(self.marked())?)),
        }
    }

    /// The mix has ended, and no edit can continue it.
    fn is_over(&self, snapshot: &Snapshot) -> bool {
        // Show the last move to its end.
        let is_still = self.page.is_none() || !snapshot.easing;
        let is_waited_for = self.is_cut_short && snapshot.decks.iter().any(|deck| deck.playing);
        let is_done = self.performed == self.score.lines().len();
        is_done && is_still && !is_waited_for && !snapshot.paused && !self.is_going()
    }

    /// The way to the start is still being worked out. Until then the engine is as it was.
    fn is_opening(&self) -> bool {
        self.page.is_some()
            && self.sent == 0
            && (matches!(self.score, Score::Scanning(_)) || self.is_going())
    }

    /// Whether a line does nothing because a hand has replaced its song, until the mix loads the
    /// next one there.
    pub(crate) fn is_cancelled(&self, line: usize) -> bool {
        if line < self.performed {
            return self.skipped.contains(&line);
        }
        let Score::Resolved(plan, _) = &self.score else {
            return false;
        };
        let loads = &plan.loads;
        let first = loads.partition_point(|load| load.line < self.performed);
        let mut to_come = loads[first..].iter().take_while(|load| load.line <= line);
        self.score.lines()[line].act.deck().is_some_and(|deck| {
            self.replaced[deck as usize] && !to_come.any(|load| load.deck == deck)
        })
    }
}

impl DjView {
    /// Performs lines on the decks as they are, without showing the lines.
    pub fn perform(&mut self, lines: Vec<Line>, cx: &mut Context<Self>) {
        self.start_performing(None, lines, false, cx);
    }

    /// Begins once the library is known, or only gets ready if it `waits`.
    fn start_performing(
        &mut self,
        written: Option<(Page, File)>,
        lines: Vec<Line>,
        waits: bool,
        cx: &mut Context<Self>,
    ) {
        self.put_mix_away(cx);
        self.send(Command::DropScore, cx);
        self.status.clear();
        if written.is_some() {
            self.choose_tab(Tab::Performance, cx);
        }
        let ticking = cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let advance = |view: &mut Self, cx: &mut Context<Self>| {
                    view.advance_performance(cx);
                    view.tell_desktop();
                };
                if view.update(cx, advance).is_err() {
                    return;
                }
            }
        });
        let (page, file) = written.unzip();
        self.performance = Some(Performance {
            page,
            file,
            score: Score::Scanning(lines.into()),
            sent: 0,
            performed: 0,
            waited: 0.0,
            next: Next::Unread,
            revision: None,
            is_cut_short: false,
            target: 0,
            going: None,
            plays_there: false,
            opens_paused: waits,
            replaced: [false; 2],
            skipped: HashSet::new(),
            shown: Vec::new(),
            seen: cx.background_executor().now(),
            _ticking: ticking,
        });
        self.advance_performance(cx);
        cx.notify();
    }

    /// Stops the music and puts the mix away. The decks can continue without it.
    pub(crate) fn eject_mix(&mut self, cx: &mut Context<Self>) {
        self.send(Command::Pause, cx);
        self.put_mix_away(cx);
    }

    /// Leaves the music playing.
    fn put_mix_away(&mut self, cx: &mut Context<Self>) {
        if self.performance.take().is_some() {
            self.dismiss(MIX_FILE, cx);
            self.drop_score(cx);
        }
    }

    fn drop_score(&mut self, cx: &mut Context<Self>) {
        self.send(Command::DropScore, cx);
        self.send(Command::Settle, cx);
    }

    pub(crate) fn has_strayed(&self) -> bool {
        self.page().is_some() && self.snapshot.strays
    }

    /// Undoes what hands have changed, and shows where the mix is.
    pub(crate) fn reset_to_mix(&mut self, cx: &mut Context<Self>) {
        // A song still loading would only stray again.
        self.music.stop_loading();
        self.send(Command::Restore, cx);
        self.look_back(cx);
    }

    pub fn is_performing(&self) -> bool {
        self.performance.is_some()
    }

    pub fn performed(&self) -> Option<usize> {
        Some(self.performance.as_ref()?.performed)
    }

    /// The marked line of the mix, counted from 1.
    pub fn line_now(&self) -> Option<usize> {
        let row = self.performance.as_ref()?.row_now()?;
        Some(row + 1)
    }

    /// Whether the mix is moving this control, or just has.
    pub(crate) fn is_shown_by_mix(&self, control: Control) -> bool {
        if let Control::Deck(id, _) = control
            && self.snapshot.deck(id).replaced
        {
            return false;
        }
        self.performance.as_ref().is_some_and(|performance| {
            let mut shown = performance.shown.iter();
            shown.any(|(moved, _)| *moved == control)
        })
    }

    /// Gives the engine what it has room for, and follows what it has done.
    pub(crate) fn advance_performance(&mut self, cx: &mut Context<Self>) {
        self.try_rehearsal(cx);
        if self.music.is_scanning() {
            return;
        }
        // Taken out, since the rest of the view is needed too.
        let Some(mut performance) = self.performance.take() else {
            return;
        };
        match self.advance(&mut performance, cx) {
            // The mix no longer controls the decks.
            Ok(true) => self.send(Command::DropScore, cx),
            Ok(false) => self.performance = Some(performance),
            Err(error) => {
                self.drop_score(cx);
                self.report(error, cx);
            }
        }
    }

    /// Returns whether the performance is over.
    fn advance(
        &mut self,
        performance: &mut Performance,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<bool> {
        if let Score::Scanning(lines) = &performance.score {
            // Find every track first, so that a mix does not fail half way.
            performance.score = Score::Resolved(self.music.plan(lines.clone())?, Phase::Starting);
            // Go to the start, however the decks were left.
            if performance.page.is_some() {
                self.go_to(performance, 0, self.lead(), cx);
            }
        }
        if performance.is_opening() {
            self.see_to_revision(performance, cx);
            return Ok(false);
        }
        // Until then, the engine's reports may be about the previous score.
        if !matches!(performance.score, Score::Resolved(_, Phase::Ready))
            && !self.remote.is_settled()
        {
            return Ok(false);
        }
        self.snapshot = self.remote.snapshot();
        if performance.observe(&self.snapshot, cx.background_executor().now()) {
            cx.notify();
        }
        if self.see_to_revision(performance, cx) {
            return Ok(false);
        }
        if let Some(page) = &mut performance.page
            && page.timing.is_none()
            && let Score::Resolved(plan, _) = &performance.score
        {
            let rehearsal = Rehearsal::new(plan.clone());
            page.timing = Some(self.find_timeline(rehearsal, cx));
        }
        if performance.queue(&mut self.remote)? {
            cx.notify();
        }
        self.read_next(performance, cx);
        Ok(performance.is_over(&self.snapshot))
    }

    /// Start loading as soon as the previous load has been performed.
    fn read_next(&self, performance: &mut Performance, cx: &mut Context<Self>) {
        let Some(load) = performance.next_load() else {
            return;
        };
        let read = self.track(load.entry.clone(), cx);
        let _task = cx.spawn(async move |view, cx| {
            let read = read.await;
            view.update(cx, |view, cx| match (read, &mut view.performance) {
                (Ok(track), Some(performance)) => {
                    performance.next = Next::Read(track);
                    view.advance_performance(cx);
                }
                (Err(error), _) => {
                    view.put_mix_away(cx);
                    view.report(error, cx);
                }
                (Ok(_), None) => {}
            })
            .ok();
        });
        performance.next = Next::Reading { _task };
    }

    /// Until the mix is open, the engine does not know about it.
    pub(crate) fn open_paused(&mut self, is_paused: bool) {
        if let Some(performance) = &mut self.performance {
            performance.opens_paused = is_paused;
            performance.plays_there = false;
        }
    }

    pub(crate) fn is_opening_mix(&self) -> bool {
        self.performance
            .as_ref()
            .is_some_and(Performance::is_opening)
    }

    /// Whether the mix is paused, or will be once open.
    pub(crate) fn is_performance_paused(&self) -> bool {
        let Some(performance) = &self.performance else {
            return false;
        };
        match performance.is_opening() {
            true => performance.opens_paused,
            false => self.snapshot.paused,
        }
    }

    /// Whether anything about it changes by itself.
    pub(crate) fn is_performance_moving(&self) -> bool {
        let is_moving = |performance: &Performance| performance.is_going() || !self.snapshot.paused;
        self.performance.as_ref().is_some_and(is_moving)
    }

    fn find_timeline(&self, mut rehearsal: Rehearsal, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |view, cx| {
            // A track that cannot be read is reported when it is needed.
            let timeline = rehearsal.timeline(&view, cx).await.ok();
            view.update(cx, |view, cx| {
                if let Some(page) = view.page_mut() {
                    page.timeline = timeline.map(Arc::new);
                    cx.notify();
                }
            })
            .ok();
        })
    }
}
