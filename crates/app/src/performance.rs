//! Performs a mix: hands it to the engine slightly ahead of time, and goes to any line of it.

mod beside;
mod going;

use crate::{
    Control, DjView,
    mix::{Act, Line, Mix},
    page::Page,
    rehearsal::{AHEAD, Load, Rehearsal},
    tabs::Tab,
};
use anyhow::Context as _;
use engine::{Command, DeckCommand, Pace, Step, Track};
use gpui::{AppContext as _, Context, Task};
use std::{
    collections::HashSet,
    fs, mem,
    path::PathBuf,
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
    pub(crate) lines: Arc<[Line]>,
    /// Lines that load tracks. `None` until the library has been scanned.
    loads: Option<Arc<[Load]>>,
    /// How many of `lines` the engine has.
    sent: usize,
    pub(crate) performed: usize,
    /// Seconds since the last moment that it waited for.
    waited: f64,
    /// The engine's reports are about this score, not the previous one.
    pub(crate) is_ready: bool,
    next: Next,
    /// The line last asked for, slightly after where the mix resumes.
    target: usize,
    going: Option<Task<()>>,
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
        match self.is_going() {
            true => self.target,
            false => self.target.max(self.performed),
        }
    }

    pub(crate) fn row_now(&self) -> Option<usize> {
        Some(self.lines.get(self.marked())?.row)
    }

    pub(crate) fn is_going(&self) -> bool {
        self.going.is_some()
    }

    /// The way to the start is still being worked out. Until then the engine is as it was.
    fn is_opening(&self) -> bool {
        self.page.is_some() && self.sent == 0 && (self.loads.is_none() || self.is_going())
    }

    /// Whether a line does nothing because a hand has replaced its song, until the mix loads the
    /// next one there.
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

    /// The next load, unless one already sent is still pending. One track ahead is enough, and each
    /// takes a lot of memory.
    fn next_load(&self) -> Option<&Load> {
        let mut loads = self.loads.iter().flat_map(|loads| loads.iter());
        loads
            .find(|load| load.line >= self.performed)
            .filter(|load| load.line == self.sent)
    }
}

impl DjView {
    /// Loads a mix, ready to be played from its start.
    pub fn load_mix(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_mix(path, true, cx);
    }

    pub fn play_mix(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_mix(path, false, cx);
    }

    fn open_mix(&mut self, path: PathBuf, waits: bool, cx: &mut Context<Self>) {
        cx.add_recent_document(&path);
        let read = cx.background_spawn(async move {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            #[expect(clippy::disallowed_methods, reason = "it is in the background")]
            let text = fs::read_to_string(&path).with_context(|| format!("{name}"))?;
            let mix = Mix::parse(&text).with_context(|| format!("{name}"))?;
            let title = path.file_stem().unwrap_or_default().to_string_lossy();
            anyhow::Ok((title.into_owned(), mix))
        });
        cx.spawn(async move |view, cx| {
            let mix = read.await;
            view.update(cx, |view, cx| match mix {
                Ok((title, mix)) => {
                    let page = Page::new(title.into(), &mix);
                    view.start_performing(Some(page), mix.lines, waits, cx);
                }
                Err(error) => view.report(error, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Performs lines on the decks as they are, without showing the lines.
    pub fn perform(&mut self, lines: Vec<Line>, cx: &mut Context<Self>) {
        self.start_performing(None, lines, false, cx);
    }

    /// Begins once the library is known, or only gets ready if it `waits`.
    fn start_performing(
        &mut self,
        page: Option<Page>,
        lines: Vec<Line>,
        waits: bool,
        cx: &mut Context<Self>,
    ) {
        self.put_mix_away(cx);
        self.send(Command::DropScore, cx);
        self.status.clear();
        if page.is_some() {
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
        self.performance = Some(Performance {
            page,
            lines: lines.into(),
            loads: None,
            sent: 0,
            performed: 0,
            waited: 0.0,
            is_ready: false,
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

    /// Stops the music and puts the mix away. The decks can continue without it.
    pub(crate) fn eject_mix(&mut self, cx: &mut Context<Self>) {
        self.send(Command::Pause, cx);
        self.put_mix_away(cx);
    }

    /// Leaves the music playing.
    fn put_mix_away(&mut self, cx: &mut Context<Self>) {
        if self.performance.take().is_some() {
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
        if performance.loads.is_none() {
            // Find every track first, so that a mix does not fail half way.
            performance.loads = Some(Load::find_all(&performance.lines, &self.music.list.items)?);
            // Go to the start, however the decks were left.
            if performance.page.is_some() {
                self.go_to(performance, 0, cx);
            }
        }
        if performance.is_opening() {
            return Ok(false);
        }
        // Until then, the engine's reports may be about the previous score.
        performance.is_ready |= self.remote.is_settled();
        if !performance.is_ready {
            return Ok(false);
        }
        self.snapshot = self.remote.snapshot();
        self.show_performed(performance, cx);
        // The library is reading new tracks anyway, and reading them twice would take longer.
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
        // Show the last move to its end.
        let is_still = performance.page.is_none() || !self.snapshot.easing;
        let is_over = performance.performed == lines.len();
        Ok(is_over && is_still && !self.snapshot.paused && performance.going.is_none())
    }

    fn show_performed(&mut self, performance: &mut Performance, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let since = now - mem::replace(&mut performance.seen, now);
        if self.snapshot.paused {
            // Moves have as far to go as before.
            for (_, until) in &mut performance.shown {
                *until += since;
            }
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

    /// The track for the next line, once it is due and has been read.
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
