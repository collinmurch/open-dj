//! Performs a mix: hands it to the engine a little ahead of time, and goes to any line of it.

use crate::{
    Control, DjView,
    language::{Act, Line},
    mix::Mix,
    mix_panel::Page,
    rehearsal::{Load, Rehearsal},
    tabs::Tab,
};
use anyhow::Context as _;
use engine::{Command, DeckCommand, Engine, Pace, Step, Track};
use gpui::{AppContext as _, Context, Task};
use std::{
    collections::HashSet,
    fs, mem,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// The engine holds a thousand steps, and a mix may be longer.
pub(crate) const AHEAD: usize = 256;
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
    /// Gets the mix in a file ready on the decks, to be played from its start.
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
            let text = fs::read_to_string(&path).with_context(|| format!("{name}"))?;
            let mix = Mix::parse(&text).with_context(|| format!("{name}"))?;
            let title = path.file_stem().unwrap_or_default().to_string_lossy();
            anyhow::Ok((title.into_owned(), mix))
        });
        cx.spawn(async move |view, cx| {
            let mix = read.await;
            view.update(cx, |view, cx| match mix {
                Ok((title, Mix { text, lines })) => {
                    let page = Page::new(title.into(), &text, &lines);
                    view.start_performing(Some(page), lines, waits, cx);
                }
                Err(error) => view.report(error, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Performs lines without showing them, on the decks as they are.
    pub fn perform(&mut self, lines: Vec<Line>, cx: &mut Context<Self>) {
        self.start_performing(None, lines, false, cx);
    }

    /// Begins once the library is known, or if it `waits`, is then only ready to.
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
        Ok(is_over && is_still && !self.snapshot.paused && performance.going.is_none())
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
        let before = performance.performed;
        performance.performed = (self.snapshot.performed as usize).min(performance.sent);
        for index in before..performance.performed {
            let line = &performance.lines[index];
            if let Some(deck) = line.act.deck() {
                let is_replaced = &mut performance.replaced[deck as usize];
                *is_replaced &= !matches!(line.act, Act::Load(..));
                if *is_replaced {
                    performance.skipped.insert(index);
                }
            }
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

    /// Goes to a little before a line of the text, or before the next that does anything, and goes on from
    /// there if anything is playing, even only a deck that a hand has started. What is playing goes on until
    /// that is ready.
    pub(crate) fn go_to_line(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(mut performance) = self.performance.take() else {
            return;
        };
        let mut lines = performance.lines.iter();
        if let Some(target) = lines.position(|line| line.row + 1 >= number) {
            let mut decks = self.snapshot.decks.iter();
            let is_heard = decks.any(|deck| deck.playing && !deck.listening);
            performance.plays_there |=
                self.snapshot.paused && is_heard && !performance.is_opening();
            self.go_to(&mut performance, target, cx);
        }
        self.performance = Some(performance);
    }

    /// Plays the mix from the line last gone to. On the way there, nothing is heard of where it was.
    pub(crate) fn play_from_there(&mut self, cx: &mut Context<Self>) {
        let is_paused = self.is_performance_paused();
        self.open_paused(false);
        match &mut self.performance {
            Some(performance) if performance.is_going() => performance.plays_there = is_paused,
            Some(_) if is_paused => self.send(Command::Resume, cx),
            _ => {}
        }
    }

    fn go_to(&self, performance: &mut Performance, target: usize, cx: &mut Context<Self>) {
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
                        if let Some(performance) = &mut view.performance {
                            performance.target = 0;
                            performance.plays_there = false;
                            if performance.sent == 0 {
                                view.put_mix_away(cx);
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
        let (is_opening, opens_paused) = (performance.sent == 0, performance.opens_paused);
        let plays_there = mem::take(&mut performance.plays_there);
        let snapshot = engine.snapshot();
        performance.performed = snapshot.performed as usize;
        performance.sent = performance.performed + snapshot.to_perform;
        performance.is_ready = false;
        performance.next = Next::Unread;
        performance.shown.clear();
        performance.skipped.clear();
        performance.replaced = [false; 2];
        if is_opening {
            // A pause of what was there before is not one of the mix.
            self.send(Command::DropScore, cx);
        }
        self.send(Command::Become(Box::new(engine)), cx);
        if is_opening && opens_paused {
            self.send(Command::Pause, cx);
        } else if plays_there {
            self.send(Command::Resume, cx);
        }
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
