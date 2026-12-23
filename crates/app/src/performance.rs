//! Performs a mix: hands it to the engine a little ahead of time, and shows it happening.

use crate::{
    Control, DjView,
    mix::{Act, Line, Mix},
    theme,
    widgets::panel,
};
use analysis::Analyzed;
use anyhow::Context as _;
use engine::{Command, DeckCommand, Engine, Pace, Step, Track, TrackId};
use gpui::{
    Context, MouseButton, PathPromptOptions, ScrollStrategy, SharedString, Task,
    UniformListScrollHandle, div, prelude::*, px, uniform_list,
};
use library::Entry;
use std::{
    collections::{HashMap, HashSet},
    fs,
    ops::Range,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// The engine holds a thousand steps, and a mix may be longer.
const AHEAD: usize = 256;
/// How many tracks to read at the same time. Each takes a lot of memory.
const TRACKS_AT_ONCE: usize = 4;
/// How often to see to a performance while the window is not being drawn.
const TICK: Duration = Duration::from_millis(100);
/// Long enough to notice what an instant change was.
const LEAST_SHOWN: Duration = Duration::from_millis(1_200);

pub(crate) struct Performance {
    /// The mix as written, unless it is only a line given to `dj`.
    text: Option<Vec<SharedString>>,
    lines: Vec<Line>,
    /// The tracks it loads, in order. `None` until the library has been looked through.
    tracks: Option<Vec<Entry>>,
    /// How many of `tracks` have been read, or are being.
    begun: usize,
    /// What is known of tracks read before, to find the way to a line that comes after them.
    outlines: HashMap<TrackId, Arc<Track>>,
    /// How many of `lines` the engine has been given.
    sent: usize,
    /// How many of those it has finished.
    performed: usize,
    /// The engine has forgotten any score before this one.
    is_ready: bool,
    reading: Option<Task<()>>,
    read: Option<Analyzed>,
    /// A track the engine has been given, but has not put on its deck.
    waiting: Option<(usize, Analyzed)>,
    /// The line asked for, while the way there is being found.
    going: Option<(usize, Task<()>)>,
    shown: Vec<(Control, Instant)>,
    scroll: UniformListScrollHandle,
    /// The line that was happening when last drawn.
    row_drawn: Option<usize>,
    /// That line is out of sight, so the text stays where it is.
    is_elsewhere: bool,
    _ticking: Task<()>,
}

impl Performance {
    /// Where in the text it is. The line being waited on is the one that is happening.
    fn row_now(&self) -> Option<usize> {
        let going = self.going.as_ref().map(|(line, _)| *line);
        let line = self.lines.get(going.unwrap_or(self.performed))?;
        Some(line.row)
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
                    let text = text.into_iter().map(SharedString::from).collect();
                    view.start_performing(Some(text), lines, cx);
                }
                Err(error) => view.report(error, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Performs lines without showing them.
    pub fn perform(&mut self, lines: Vec<Line>, cx: &mut Context<Self>) {
        self.start_performing(None, lines, cx);
    }

    fn start_performing(
        &mut self,
        text: Option<Vec<SharedString>>,
        lines: Vec<Line>,
        cx: &mut Context<Self>,
    ) {
        self.status = None;
        self.send(Command::DropScore, cx);
        let ticking = cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if view.update(cx, Self::advance_performance).is_err() {
                    return;
                }
            }
        });
        self.performance = Some(Performance {
            text,
            lines,
            tracks: None,
            begun: 0,
            outlines: HashMap::new(),
            sent: 0,
            performed: 0,
            is_ready: false,
            reading: None,
            read: None,
            waiting: None,
            going: None,
            shown: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            row_drawn: None,
            is_elsewhere: false,
            _ticking: ticking,
        });
        self.advance_performance(cx);
        cx.notify();
    }

    /// Puts the mix away. The music goes on.
    pub fn stop_performing(&mut self, cx: &mut Context<Self>) {
        if self.performance.take().is_some() {
            self.send(Command::DropScore, cx);
        }
    }

    pub fn is_performing(&self) -> bool {
        self.performance.is_some()
    }

    /// The line of the mix that is happening, counted from 1.
    pub fn line_now(&self) -> Option<usize> {
        let row = self.performance.as_ref()?.row_now()?;
        Some(row + 1)
    }

    pub(crate) fn is_showing_mix(&self) -> bool {
        self.performance
            .as_ref()
            .is_some_and(|performance| performance.text.is_some())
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
                self.send(Command::DropScore, cx);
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
        if performance.tracks.is_none() {
            performance.tracks = Some(self.find_tracks(&performance.lines)?);
        }
        // Until then, what the engine reports may be about the score before.
        performance.is_ready |= self.remote.is_settled();
        if performance.is_ready {
            self.show_performed(performance, cx);
        }
        while performance.is_ready && performance.sent - performance.performed < AHEAD {
            let Some(line) = performance.lines.get(performance.sent) else {
                break;
            };
            let step = match &line.act {
                Act::Step(step) => step.clone(),
                // One track ahead is enough to be in time, and each takes a lot of memory.
                Act::Load(..) if performance.waiting.is_some() => break,
                Act::Load(deck, _) => {
                    let Some(read) = performance.read.take() else {
                        self.read_next(performance, cx);
                        break;
                    };
                    let track = read.track.clone();
                    performance.waiting = Some((performance.sent, read));
                    Step::Deck(*deck, DeckCommand::Load(track))
                }
            };
            self.send(Command::Later(step), cx);
            performance.sent += 1;
        }
        // Someone following along sees the last move to its end.
        let settled = performance.text.is_none() || !self.remote.snapshot().easing;
        let over = performance.performed == performance.lines.len();
        Ok(performance.is_ready && over && settled && performance.going.is_none())
    }

    fn show_performed(&mut self, performance: &mut Performance, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let snapshot = self.remote.snapshot();
        let beat = snapshot
            .decks
            .iter()
            .find(|deck| deck.playing)
            .and_then(|deck| deck.bpm)
            .map_or(0.5, |bpm| 60.0 / bpm);
        let before = performance.performed;
        performance.performed = (snapshot.performed as usize).min(performance.sent);
        for index in before..performance.performed {
            if let Some((_, read)) = performance
                .waiting
                .take_if(|(waiting, _)| *waiting == index)
                && let Act::Load(deck, _) = performance.lines[index].act
            {
                self.loaded[deck as usize] = Some(read);
            }
            if let Some((control, pace)) = performance.lines[index].shows {
                let lasts = match pace {
                    Pace::Gentle => 0.0,
                    Pace::Seconds(seconds) => seconds,
                    Pace::Beats(beats) => beats * beat,
                };
                let lasts = Duration::from_secs_f64(lasts.min(3_600.0)).max(LEAST_SHOWN);
                performance.shown.retain(|(shown, _)| *shown != control);
                performance.shown.push((control, now + lasts));
            }
        }
        performance.shown.retain(|(_, until)| *until > now);
        if performance.performed > before {
            if !performance.is_elsewhere
                && let Some(line) = performance.lines.get(performance.performed)
            {
                let row = line.row;
                performance
                    .scroll
                    .scroll_to_item(row, ScrollStrategy::Center);
            }
            cx.notify();
        }
    }

    /// Goes on from a line of the text, or from the next that does anything. What is playing goes on
    /// until that is ready.
    pub(crate) fn go_to_line(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(performance) = &self.performance else {
            return;
        };
        let Some(tracks) = performance.tracks.clone() else {
            return;
        };
        let lines = &performance.lines;
        let Some(target) = lines.iter().position(|line| line.row + 1 >= number) else {
            return;
        };
        let is_load = |line: &&Line| matches!(line.act, Act::Load(..));
        let loads = lines[..target].iter().filter(is_load).count();
        // As far as the engine would have been given, which is one track ahead.
        let mut later = (target..lines.len()).filter(|index| is_load(&&lines[*index]));
        let end = later.nth(1).unwrap_or(lines.len());
        let lines = lines[..end].to_vec();
        let given = lines.iter().filter(is_load).count();

        // Of the others, only an outline is needed.
        let mut heard = [None; 2];
        for (line, entry) in lines.iter().filter(is_load).zip(&tracks[..loads]) {
            if let Act::Load(deck, _) = line.act {
                heard[deck as usize] = Some(entry.id);
            }
        }
        let heard = heard.into_iter().flatten();
        let heard = heard.chain(tracks[loads..given].iter().map(|entry| entry.id));
        let heard = heard.collect::<HashSet<_>>();

        let waiting = performance.waiting.as_ref().map(|(_, read)| read);
        let at_hand = self.loaded.iter().flatten();
        let at_hand = at_hand.chain(waiting).chain(&performance.read);
        let mut whole = at_hand
            .map(|read| (read.track.id, read.clone()))
            .collect::<HashMap<_, _>>();
        let mut outlines = performance.outlines.clone();
        let mut asked = HashSet::new();
        let missing = tracks[..given].iter().filter(|entry| {
            let is_known = whole.contains_key(&entry.id)
                || !heard.contains(&entry.id) && outlines.contains_key(&entry.id);
            !is_known && asked.insert(entry.id)
        });
        let missing = missing.cloned().collect::<Vec<_>>();

        let sample_rate = self.remote.sample_rate();
        let monitors = self.remote.snapshot().decks.map(|deck| deck.monitor);
        let going = cx.spawn(async move |view, cx| {
            let ready = async {
                for few in missing.chunks(TRACKS_AT_ONCE) {
                    let reading = few.iter().map(|entry| {
                        view.update(cx, |view, cx| view.read_track(entry.clone(), cx))
                    });
                    for reading in reading.collect::<anyhow::Result<Vec<_>>>()? {
                        let (read, track, summary) = reading.await?;
                        view.update(cx, |view, cx| view.show_summary(track, summary, cx))?;
                        outlines.insert(track, Arc::new(read.track.outline()));
                        if heard.contains(&track) {
                            whole.insert(track, read);
                        }
                    }
                }
                let mut tracks = tracks.iter();
                let steps = lines.iter().map(|line| match &line.act {
                    Act::Step(step) => Some(step.clone()),
                    Act::Load(deck, _) => {
                        let track = tracks.next()?.id;
                        let whole = whole.get(&track).map(|read| &read.track);
                        let track = whole.or_else(|| outlines.get(&track))?;
                        Some(Step::Deck(*deck, DeckCommand::Load(track.clone())))
                    }
                });
                let steps = steps.collect::<Option<Vec<_>>>();
                let steps = steps.context("a track in the mix was not read")?;
                let engine = cx.background_spawn(async move {
                    Engine::rehearse(sample_rate, monitors, &steps, target).map(Box::new)
                });
                let engine = engine.await;
                engine.with_context(|| format!("The mix never gets to line {number}"))
            };
            let ready: anyhow::Result<Box<Engine>> = ready.await;
            view.update(cx, |view, cx| {
                let Some(performance) = &mut view.performance else {
                    return;
                };
                performance.going = None;
                let engine = match ready {
                    Ok(engine) => engine,
                    Err(error) => return view.report(error, cx),
                };
                performance.sent = lines.len();
                performance.performed = engine.snapshot().performed as usize;
                performance.is_ready = false;
                performance.begun = given;
                performance.reading = None;
                performance.read = None;
                performance.waiting = None;
                performance.shown.clear();
                performance.outlines = outlines;
                view.loaded = [None, None];
                let loads = lines.iter().enumerate().filter(|(_, line)| is_load(line));
                for ((index, line), entry) in loads.zip(performance.tracks.iter().flatten()) {
                    let read = whole.get(&entry.id).cloned();
                    if let Act::Load(deck, _) = line.act {
                        if index < performance.performed {
                            view.loaded[deck as usize] = read;
                        } else {
                            performance.waiting = read.map(|read| (index, read));
                        }
                    }
                }
                view.send(Command::Become(engine), cx);
            })
            .ok();
        });
        if let Some(performance) = &mut self.performance {
            performance.going = Some((target, going));
        }
        cx.notify();
    }

    /// Notices whether someone has scrolled away from the line that is happening, to look at another.
    /// To be called before drawing, while it is known where everything was last drawn.
    pub(crate) fn notice_scrolling(&mut self) {
        let Some(performance) = &mut self.performance else {
            return;
        };
        let bounds = self.bounds.borrow();
        let is_drawn = bounds.keys().any(|on| matches!(on, Control::Line(_)));
        performance.is_elsewhere = is_drawn
            && performance
                .row_drawn
                .is_some_and(|row| !bounds.contains_key(&Control::Line(row + 1)));
    }

    fn read_next(&mut self, performance: &mut Performance, cx: &mut Context<Self>) {
        if performance.reading.is_some() {
            return;
        }
        let tracks = performance.tracks.as_ref();
        let Some(entry) = tracks.and_then(|tracks| tracks.get(performance.begun).cloned()) else {
            return;
        };
        performance.begun += 1;
        let read = self.read_track(entry, cx);
        performance.reading = Some(cx.spawn(async move |view, cx| {
            let read = read.await;
            view.update(cx, |view, cx| {
                let Some(performance) = &mut view.performance else {
                    return;
                };
                performance.reading = None;
                match read {
                    Ok((read, track, summary)) => {
                        let outline = Arc::new(read.track.outline());
                        performance.outlines.insert(track, outline);
                        performance.read = Some(read);
                        view.show_summary(track, summary, cx);
                        view.advance_performance(cx);
                    }
                    Err(error) => {
                        view.stop_performing(cx);
                        view.report(error, cx);
                    }
                }
            })
            .ok();
        }));
    }

    /// Finds every track before starting, so that a mix does not fail half way.
    fn find_tracks(&self, lines: &[Line]) -> anyhow::Result<Vec<Entry>> {
        let titles = lines.iter().filter_map(|line| match &line.act {
            Act::Load(_, title) => Some(title),
            Act::Step(_) => None,
        });
        titles.map(|title| self.find_track(title)).collect()
    }

    fn find_track(&self, title: &str) -> anyhow::Result<Entry> {
        let wanted = title.to_lowercase();
        let titled = |entry: &&Entry| entry.title.to_lowercase() == wanted;
        if let Some(entry) = self.entries.iter().find(titled) {
            return Ok(entry.clone());
        }
        let mut entries = self.entries.iter();
        let mut like = entries.by_ref().filter(|entry| {
            let title = entry.title.to_lowercase();
            title.contains(&wanted)
        });
        match (like.next(), like.next()) {
            (Some(entry), None) => Ok(entry.clone()),
            (None, _) => Err(anyhow::anyhow!("No track in the library is called {title}")),
            (Some(one), Some(two)) => Err(anyhow::anyhow!(
                "{title} could be {} or {}",
                one.title,
                two.title
            )),
        }
    }

    /// The mix as it was written, following along.
    pub(crate) fn mix_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if let Some(performance) = &mut self.performance {
            performance.row_drawn = performance.row_now();
        }
        let performance = self.performance.as_ref();
        let rows = performance.and_then(|performance| performance.text.as_ref());
        let rows = rows.map_or(0, Vec::len);
        let list = uniform_list(
            "mix",
            rows,
            cx.processor(|view, rows: Range<usize>, _, cx| {
                rows.map(|row| view.mix_row(row, cx)).collect::<Vec<_>>()
            }),
        )
        .size_full();
        let list = match performance {
            Some(performance) => list.track_scroll(&performance.scroll),
            None => list,
        };
        let is_open = self.panels().library_open;
        panel()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.browser_heading(cx))
            .when(is_open, |panel| {
                panel.child(div().flex_1().min_h_0().child(list))
            })
    }

    fn mix_row(&self, row: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let performance = self.performance.as_ref();
        let text = performance
            .and_then(|performance| performance.text.as_ref()?.get(row))
            .cloned()
            .unwrap_or_default();
        let now = performance.and_then(Performance::row_now);
        let is_note = text.trim_start().starts_with('#');
        let color = match now {
            Some(now) if now == row => theme::text(),
            _ if is_note => theme::text().opacity(0.75),
            _ => theme::muted(),
        };
        let control = Control::Line(row + 1);
        self.area(control, cx)
            .h(px(20.0))
            .px_3()
            .rounded_sm()
            .text_size(px(12.0))
            .text_color(color)
            .map(|line| match is_note {
                true => line,
                false => line.font_family(theme::NUMBER_FONT),
            })
            .cursor_pointer()
            .hover(|style| style.bg(theme::raised()))
            .when(now == Some(row), |line| line.bg(theme::hovered()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| view.press(control, cx)),
            )
            .child(text)
    }
}
