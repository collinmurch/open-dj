//! Performs a mix: hands it to the engine a little ahead of time, and goes to any line of it.

mod beside;
mod difference;
mod file;
mod going;
mod revising;

use crate::{
    Control, DjView,
    mix::{Act, Line},
    page::Page,
    rehearsal::{AHEAD, Load, Rehearsal},
    tabs::Tab,
};
use engine::{Command, DeckCommand, Pace, Snapshot, Step, Track};
use file::File;
use going::Going;
use gpui::{Context, Task};
use std::{
    collections::HashSet,
    mem,
    sync::Arc,
    time::{Duration, Instant},
};

/// How often to see to a performance while the window is not being drawn.
const TICK: Duration = Duration::from_millis(100);
/// Long enough to notice what an instant change was.
const LEAST_SHOWN: Duration = Duration::from_millis(1_200);

pub(crate) struct Performance {
    /// The mix as written, unless it is only a few lines given to `dj`.
    pub(crate) page: Option<Page>,
    /// Where that is.
    file: Option<File>,
    pub(crate) lines: Arc<[Line]>,
    /// The lines that load tracks. `None` until the library has been looked through.
    loads: Option<Arc<[Load]>>,
    /// How many of `lines` the engine has been given.
    sent: usize,
    /// How many of those it has finished.
    pub(crate) performed: usize,
    /// How many seconds ago the last moment was that it waited for.
    waited: f64,
    /// What the engine reports is about this score, not the one before.
    pub(crate) is_ready: bool,
    /// The engine has been told to forget some of what it was sent.
    is_rewriting: bool,
    next: Next,
    /// The line last asked for, which is a little ahead of where the mix goes on from.
    target: usize,
    /// Finds the way there.
    going: Option<Going>,
    /// Paused, it is to be played once it is there.
    plays_there: bool,
    /// It is not to play as soon as it is open.
    opens_paused: bool,
    /// Which decks have another song than the mix put there, when last seen to.
    replaced: [bool; 2],
    /// The lines that were for a song that was gone, so nothing came of them.
    skipped: HashSet<usize>,
    /// What the mix has moved lately, and until when to say so.
    shown: Vec<(Control, Instant)>,
    /// When that was last seen to.
    seen: Instant,
    _ticking: Task<()>,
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
    /// The line to look out for: the one asked for until it has happened, then the one being waited on.
    pub(crate) fn marked(&self) -> usize {
        match self.is_elsewhere() {
            true => self.target,
            false => self.target.max(self.performed),
        }
    }

    /// Where in the text that is.
    pub(crate) fn row_now(&self) -> Option<usize> {
        Some(self.lines.get(self.marked())?.row)
    }

    pub(crate) fn is_going(&self) -> bool {
        self.going.is_some()
    }

    /// The mix is on its way to a line that was asked for, so where it is now no longer matters.
    fn is_elsewhere(&self) -> bool {
        self.going
            .as_ref()
            .is_some_and(|going| going.lead.is_some())
    }

    /// Where to go on from to be where the mix is, or is about to be: a line, and how many seconds before it.
    /// `None` until it is known when everything happens.
    fn place(&self) -> Option<(usize, f64)> {
        match self.going.as_ref().and_then(|going| going.lead) {
            Some(lead) => Some((self.target, lead)),
            None => Some((self.marked(), self.until(self.marked())?)),
        }
    }

    /// Whether the last line has been, and nothing can come after it.
    fn is_over(&self, snapshot: &Snapshot) -> bool {
        // Someone following along sees the last move to its end.
        let is_still = self.page.is_none() || !snapshot.easing;
        let is_cut_short = self.file.as_ref().is_some_and(|file| file.is_cut_short);
        let is_waited_for = is_cut_short && snapshot.decks.iter().any(|deck| deck.playing);
        let is_done = self.performed == self.lines.len();
        is_done && is_still && !is_waited_for && !snapshot.paused && !self.is_going()
    }

    /// The way to the start is still to be found, and until then the engine is where it was.
    fn is_opening(&self) -> bool {
        self.page.is_some() && self.sent == 0 && (self.loads.is_none() || self.is_going())
    }

    /// Whether nothing comes of a line, as it is about a song that a hand has put another in place of. So
    /// it goes until the mix loads the next one there.
    pub(crate) fn is_cancelled(&self, line: usize) -> bool {
        if line < self.performed {
            return self.skipped.contains(&line);
        }
        let loads = self.loads.iter().flat_map(|loads| loads.iter());
        let mut to_come = loads.filter(|load| (self.performed..=line).contains(&load.line));
        self.lines[line].act.deck().is_some_and(|deck| {
            self.replaced[deck as usize] && !to_come.any(|load| load.deck == deck)
        })
    }

    /// Of the next line to be sent, unless one sent before it has yet to be put on its deck. One
    /// track ahead is enough to be in time, and each takes a lot of memory.
    fn next_load(&self) -> Option<&Load> {
        let mut loads = self.loads.iter().flat_map(|loads| loads.iter());
        loads
            .find(|load| load.line >= self.performed)
            .filter(|load| load.line == self.sent)
    }
}

impl DjView {
    /// Performs lines without showing them, on the decks as they are.
    pub fn perform(&mut self, lines: Vec<Line>, cx: &mut Context<Self>) {
        self.start_performing(None, lines, false, cx);
    }

    /// Begins once the library is known, or if it `waits`, is then only ready to.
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
            lines: lines.into(),
            loads: None,
            sent: 0,
            performed: 0,
            waited: 0.0,
            is_ready: false,
            is_rewriting: false,
            next: Next::Unread,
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

    /// Stops the music, and puts the mix away. The decks can go on from there without it.
    pub(crate) fn eject_mix(&mut self, cx: &mut Context<Self>) {
        self.send(Command::Pause, cx);
        self.put_mix_away(cx);
    }

    /// The music goes on.
    fn put_mix_away(&mut self, cx: &mut Context<Self>) {
        if self.performance.take().is_some() {
            self.drop_score(cx);
        }
    }

    fn drop_score(&mut self, cx: &mut Context<Self>) {
        self.send(Command::DropScore, cx);
        self.send(Command::Settle, cx);
    }

    /// Whether hands have made anything other than as the mix has it.
    pub(crate) fn has_strayed(&self) -> bool {
        self.page().is_some() && self.snapshot.strays
    }

    /// Makes everything as the mix has it by now, and shows where that is.
    pub(crate) fn reset_to_mix(&mut self, cx: &mut Context<Self>) {
        // A song on its way to a deck would only stray again.
        self.music.stop_loading();
        self.send(Command::Restore, cx);
        self.look_back(cx);
    }

    pub fn is_performing(&self) -> bool {
        self.performance.is_some()
    }

    /// How many lines of what is being performed have been.
    pub fn performed(&self) -> Option<usize> {
        Some(self.performance.as_ref()?.performed)
    }

    /// The line of the mix that is marked, counted from 1.
    pub fn line_now(&self) -> Option<usize> {
        let row = self.performance.as_ref()?.row_now()?;
        Some(row + 1)
    }

    /// Whether the mix is moving this control, or has just done so.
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

    /// Gives the engine what it has room for, and notices what it has done.
    pub(crate) fn advance_performance(&mut self, cx: &mut Context<Self>) {
        if self.music.is_scanning() {
            return;
        }
        // Taken out while it is worked on, as the rest of the view is needed too.
        let Some(mut performance) = self.performance.take() else {
            return;
        };
        match self.advance(&mut performance, cx) {
            // The decks are no longer the mix's.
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
        if performance.loads.is_none() {
            // Every track is found before starting, so that a mix does not fail half way.
            performance.loads = Some(Load::find_all(&performance.lines, &self.music.list.items)?);
            // However the decks were left, a mix begins as if it were gone back to.
            if performance.page.is_some() {
                self.go_to(performance, 0, self.lead(), cx);
            }
        }
        if performance.is_opening() {
            self.see_to_revision(performance, cx);
            return Ok(false);
        }
        // Until then, what the engine reports may be about the score before.
        performance.is_ready |= self.remote.is_settled();
        if !performance.is_ready {
            return Ok(false);
        }
        self.snapshot = self.remote.snapshot();
        self.show_performed(performance, cx);
        if self.see_to_revision(performance, cx) {
            return Ok(false);
        }
        // The library reads new tracks by itself, and reading them twice would only take longer.
        if self.music.unread() == 0
            && let (Some(page), Some(loads)) = (&mut performance.page, &performance.loads)
            && page.timing.is_none()
        {
            let rehearsal = Rehearsal::new(performance.lines.clone(), loads.clone());
            page.timing = Some(self.find_timeline(rehearsal, cx));
        }
        let lines = performance.lines.clone();
        while performance.sent - performance.performed < AHEAD
            && let Some(line) = lines.get(performance.sent)
        {
            let step = match &line.act {
                Act::Step(step) => step.clone(),
                Act::Say(_) | Act::Block(..) => Step::Event,
                Act::Load(deck, _) => match self.next_track(performance, cx) {
                    Some(track) => Step::Deck(*deck, DeckCommand::Load(track)),
                    None => break,
                },
            };
            self.send(Command::Later(step), cx);
            performance.sent += 1;
        }
        Ok(performance.is_over(&self.snapshot))
    }

    fn show_performed(&mut self, performance: &mut Performance, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let since = now - mem::replace(&mut performance.seen, now);
        if self.snapshot.paused {
            // What it moves has as far to go as before.
            for (_, until) in &mut performance.shown {
                *until += since;
            }
        }
        if mem::take(&mut performance.is_rewriting) {
            performance.sent = self.snapshot.performed as usize + self.snapshot.to_perform;
            performance.next = Next::Unread;
        }
        let before = performance.performed;
        performance.performed = (self.snapshot.performed as usize).min(performance.sent);
        performance.waited = self.snapshot.waited;
        for index in before..performance.performed {
            let line = &performance.lines[index];
            if let Some(deck) = line.act.deck() {
                let is_replaced = &mut performance.replaced[deck as usize];
                *is_replaced &= !matches!(line.act, Act::Load(..));
                if *is_replaced {
                    performance.skipped.insert(index);
                }
            }
            for control in line.shows.iter().copied() {
                let lasts = match line.pace {
                    Pace::Gentle => 0.0,
                    Pace::Seconds(seconds) => seconds,
                    Pace::Beats(beats) => beats * self.snapshot.beat,
                };
                let lasts = Duration::from_secs_f64(lasts.min(3_600.0)).max(LEAST_SHOWN);
                performance.shown.retain(|(shown, _)| *shown != control);
                performance.shown.push((control, now + lasts));
            }
        }
        performance.shown.retain(|(_, until)| *until > now);
        performance.replaced = self.snapshot.decks.map(|deck| deck.replaced);
        if performance.performed > before {
            cx.notify();
        }
    }

    /// The track for the next line to be sent, once it is time for it and it has been read.
    fn next_track(
        &self,
        performance: &mut Performance,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Track>> {
        let entry = performance.next_load()?.entry.clone();
        match mem::take(&mut performance.next) {
            Next::Read(track) => return Some(track),
            Next::Unread => {
                let read = self.track(entry, cx);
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
            reading => performance.next = reading,
        }
        None
    }

    /// Until the mix is open, the engine knows nothing of it.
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

    /// Whether the mix is waiting to be played, or will be as soon as it is open.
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
