//! Performs a mix: hands it to the engine a little ahead of time, and goes to any line of it.

use crate::{
    Control, DjView,
    language::{Act, Line},
    mix::Mix,
    mix_panel::Page,
    rehearsal::{Load, Rehearsal},
};
use anyhow::Context as _;
use engine::{Command, DeckCommand, Engine, Pace, Step, Track};
use gpui::{AppContext as _, Context, PathPromptOptions, Task};
use std::{
    fs, mem,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// The engine holds a thousand steps, and a mix may be longer.
const AHEAD: usize = 256;
/// How often to see to a performance while the window is not being drawn.
const TICK: Duration = Duration::from_millis(100);
/// Long enough to notice what an instant change was.
const LEAST_SHOWN: Duration = Duration::from_millis(1_200);

pub(crate) struct Performance {
    /// The mix as written, unless it is only a few lines given to `dj`.
    pub(crate) page: Option<Page>,
    pub(crate) lines: Arc<[Line]>,
    /// The lines that load tracks. `None` until the library has been looked through.
    loads: Option<Arc<[Load]>>,
    /// How many of `lines` the engine has been given.
    sent: usize,
    /// How many of those it has finished.
    pub(crate) performed: usize,
    /// What the engine reports is about this score, not the one before.
    pub(crate) is_ready: bool,
    next: Next,
    /// The line last asked for, which is a little ahead of where the mix goes on from.
    target: usize,
    /// Finds the way there.
    going: Option<Task<()>>,
    /// What the mix has moved lately, and until when to say so.
    shown: Vec<(Control, Instant)>,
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
        match self.is_going() {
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

    /// The way to the start is being found, and until then the engine is still where it was.
    fn is_opening(&self) -> bool {
        self.is_going() && self.sent == 0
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
    pub(crate) fn choose_mix(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Perform".into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(mut files))) = chosen.await
                && let Some(file) = files.pop()
            {
                view.update(cx, |view, cx| view.open_mix(file, cx)).ok();
            }
        })
        .detach();
    }

    /// Performs the mix in a file, once the library is known.
    pub fn open_mix(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let text = fs::read_to_string(&path).with_context(|| format!("{name}"))?;
            Mix::parse(&text).with_context(|| format!("{name}"))
        });
        cx.spawn(async move |view, cx| {
            let mix = read.await;
            view.update(cx, |view, cx| match mix {
                Ok(Mix { text, lines }) => {
                    let page = Page::new(text, &lines);
                    view.start_performing(Some(page), lines, cx);
                }
                Err(error) => view.report(error, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Performs lines without showing them, on the decks as they are.
    pub fn perform(&mut self, lines: Vec<Line>, cx: &mut Context<Self>) {
        self.send(Command::DropScore, cx);
        self.start_performing(None, lines, cx);
    }

    fn start_performing(&mut self, page: Option<Page>, lines: Vec<Line>, cx: &mut Context<Self>) {
        self.stop_performing(cx);
        self.status = None;
        let ticking = cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if view.update(cx, Self::advance_performance).is_err() {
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
            is_ready: false,
            next: Next::Unread,
            target: 0,
            going: None,
            shown: Vec::new(),
            _ticking: ticking,
        });
        self.advance_performance(cx);
        cx.notify();
    }

    /// Puts the mix away. The music goes on.
    pub fn stop_performing(&mut self, cx: &mut Context<Self>) {
        if self.performance.take().is_some() {
            self.drop_score(cx);
        }
    }

    fn drop_score(&mut self, cx: &mut Context<Self>) {
        self.send(Command::DropScore, cx);
        self.send(Command::Settle, cx);
    }

    pub fn is_performing(&self) -> bool {
        self.performance.is_some()
    }

    /// The line of the mix that is marked, counted from 1.
    pub fn line_now(&self) -> Option<usize> {
        let row = self.performance.as_ref()?.row_now()?;
        Some(row + 1)
    }

    /// Whether the mix is moving this control, or has just done so.
    pub(crate) fn is_shown_by_mix(&self, control: Control) -> bool {
        self.performance.as_ref().is_some_and(|performance| {
            let mut shown = performance.shown.iter();
            shown.any(|(moved, _)| *moved == control)
        })
    }

    /// Gives the engine what it has room for, and notices what it has done.
    pub(crate) fn advance_performance(&mut self, cx: &mut Context<Self>) {
        if self.is_scanning {
            return;
        }
        // Taken out while it is worked on, as the rest of the view is needed too.
        let Some(mut performance) = self.performance.take() else {
            return;
        };
        match self.advance(&mut performance, cx) {
            Ok(true) => cx.notify(),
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
            performance.loads = Some(Load::find_all(&performance.lines, &self.entries)?);
            // However the decks were left, a mix begins as if it were gone back to.
            if performance.page.is_some() {
                self.go_to(performance, 0, cx);
            }
        }
        if performance.is_opening() {
            return Ok(false);
        }
        // Until then, what the engine reports may be about the score before.
        performance.is_ready |= self.remote.is_settled();
        if !performance.is_ready {
            return Ok(false);
        }
        self.snapshot = self.remote.snapshot();
        self.show_performed(performance, cx);
        // The library reads new tracks by itself, and reading them twice would only take longer.
        if self.unread == 0
            && let (Some(page), Some(loads)) = (&mut performance.page, &performance.loads)
            && page.timing.is_none()
        {
            let rehearsal = Rehearsal::new(performance.lines.clone(), loads.clone());
            page.timing = Some(self.find_times(rehearsal, cx));
        }
        let lines = performance.lines.clone();
        while performance.sent - performance.performed < AHEAD
            && let Some(line) = lines.get(performance.sent)
        {
            let step = match &line.act {
                Act::Step(step) => step.clone(),
                Act::Load(deck, _) => match self.next_track(performance, cx) {
                    Some(track) => Step::Deck(*deck, DeckCommand::Load(track)),
                    None => break,
                },
            };
            self.send(Command::Later(step), cx);
            performance.sent += 1;
        }
        // Someone following along sees the last move to its end.
        let is_still = performance.page.is_none() || !self.snapshot.easing;
        let is_over = performance.performed == lines.len();
        Ok(is_over && is_still && performance.going.is_none())
    }

    fn show_performed(&mut self, performance: &mut Performance, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let before = performance.performed;
        performance.performed = (self.snapshot.performed as usize).min(performance.sent);
        for line in &performance.lines[before..performance.performed] {
            if let Some((control, pace)) = line.shows {
                let lasts = match pace {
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
        if performance.performed > before {
            if let (Some(page), Some(row)) = (&performance.page, performance.row_now()) {
                page.follow(row);
            }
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
                            view.stop_performing(cx);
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

    /// Goes on from a little before a line of the text, or before the next that does anything. What is
    /// playing goes on until that is ready.
    pub(crate) fn go_to_line(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(mut performance) = self.performance.take() else {
            return;
        };
        let mut lines = performance.lines.iter();
        if let Some(target) = lines.position(|line| line.row + 1 >= number) {
            self.go_to(&mut performance, target, cx);
        }
        self.performance = Some(performance);
    }

    fn go_to(&self, performance: &mut Performance, target: usize, cx: &mut Context<Self>) {
        let Some(loads) = &performance.loads else {
            return;
        };
        let lines = &performance.lines;
        // The engine is given one track ahead, as there may be no time to read it later.
        let mut later = loads.iter().filter(|load| load.line > target);
        let end = later.nth(1).map_or(lines.len(), |load| load.line);
        let mut rehearsal = Rehearsal::new(lines.clone(), loads.clone());
        rehearsal.end = end.min(target + AHEAD);
        let going = cx.spawn(async move |view, cx| {
            let ready = rehearsal.go_to(target, &view, cx).await;
            view.update(cx, |view, cx| {
                if let Some(performance) = &mut view.performance {
                    performance.going = None;
                }
                match ready {
                    Ok(engine) => view.go_on_from(engine, cx),
                    Err(error) => {
                        if let Some(performance) = &mut view.performance {
                            performance.target = 0;
                            if performance.sent == 0 {
                                view.stop_performing(cx);
                            }
                        }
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

    /// Goes over to an engine that has rehearsed.
    fn go_on_from(&mut self, engine: Engine, cx: &mut Context<Self>) {
        let Some(performance) = &mut self.performance else {
            return;
        };
        let snapshot = engine.snapshot();
        performance.performed = snapshot.performed as usize;
        performance.sent = performance.performed + snapshot.to_perform;
        performance.is_ready = false;
        performance.next = Next::Unread;
        performance.shown.clear();
        self.send(Command::Become(Box::new(engine)), cx);
    }

    fn find_times(&self, mut rehearsal: Rehearsal, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |view, cx| {
            // A track that cannot be read is reported when it is needed.
            let times = rehearsal.times(&view, cx).await.unwrap_or_default();
            view.update(cx, |view, cx| {
                let performance = view.performance.as_mut();
                if let Some(page) = performance.and_then(|performance| performance.page.as_mut()) {
                    page.times = times;
                    cx.notify();
                }
            })
            .ok();
        })
    }
}
