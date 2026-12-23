//! Performs a mix: hands it to the engine a little ahead of time, and shows it happening.

use crate::{
    Control, DjView,
    mix::{Act, Line, Mix},
    rehearsal::Rehearsal,
    theme,
    widgets::{number, panel},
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
    collections::{HashMap, VecDeque},
    fs,
    ops::Range,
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
    /// Tracks the engine has been given, but has not put on their decks.
    waiting: VecDeque<Analyzed>,
    /// The line asked for, while the way there is being found.
    going: Option<(usize, Task<()>)>,
    shown: Vec<(Control, Instant)>,
    /// Finds `times`, which takes reading every track.
    timing: Option<Task<()>>,
    /// How many seconds into the mix each of `lines` is performed, once that is known.
    times: Vec<f64>,
    /// For each row that waits for a moment, which of `lines` do, as it may be repeated.
    moments: HashMap<usize, Vec<usize>>,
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

    /// How long until the next moment, when the last was so many seconds ago.
    fn remaining(&self, waited: f64) -> Option<f64> {
        let done = &self.lines[..self.performed];
        let last = done.iter().rposition(|line| line.waits());
        let last = last.map_or(0.0, |last| {
            self.times.get(last).copied().unwrap_or_default()
        });
        Some(self.times.get(self.performed)? - last - waited)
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
        self.stop_performing(cx);
        self.status = None;
        self.send(Command::DropScore, cx);
        let mut moments = HashMap::<_, Vec<_>>::new();
        let mut before = None;
        for (index, line) in lines.iter().enumerate() {
            // Going back up the text, it is only what is left of a round.
            if line.waits() && before < Some(line.row) {
                moments.entry(line.row).or_default().push(index);
            }
            before = Some(line.row);
        }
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
            waiting: VecDeque::new(),
            going: None,
            shown: Vec::new(),
            timing: None,
            times: Vec::new(),
            moments,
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
        if performance.tracks.is_none() {
            performance.tracks = Some(self.find_tracks(&performance.lines)?);
        }
        // Until then, what the engine reports may be about the score before.
        performance.is_ready |= self.remote.is_settled();
        if performance.is_ready {
            self.show_performed(performance, cx);
        }
        // The first track to play comes first.
        if performance.text.is_some() && performance.performed > 0 && performance.timing.is_none() {
            performance.timing = Some(self.find_times(performance, cx));
        }
        while performance.is_ready && performance.sent - performance.performed < AHEAD {
            let Some(line) = performance.lines.get(performance.sent) else {
                break;
            };
            let step = match &line.act {
                Act::Step(step) => step.clone(),
                // One track ahead is enough to be in time, and each takes a lot of memory.
                Act::Load(..) if !performance.waiting.is_empty() => break,
                Act::Load(deck, _) => {
                    let Some(read) = performance.read.take() else {
                        self.read_next(performance, cx);
                        break;
                    };
                    let track = read.track.clone();
                    performance.waiting.push_back(read);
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
            if let Act::Load(deck, _) = performance.lines[index].act {
                self.loaded[deck as usize] = performance.waiting.pop_front();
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
                && let Some(row) = performance.row_now()
            {
                performance
                    .scroll
                    .scroll_to_item(row, ScrollStrategy::Center);
            }
            cx.notify();
        }
    }

    /// Goes on from a little before a line of the text, or before the next that does anything. What is
    /// playing goes on until that is ready.
    pub(crate) fn go_to_line(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(performance) = &self.performance else {
            return;
        };
        let Some(entries) = performance.tracks.clone() else {
            return;
        };
        let lines = &performance.lines;
        let Some(target) = lines.iter().position(|line| line.row + 1 >= number) else {
            return;
        };
        // The engine is given one track ahead.
        let is_load = |index: &usize| matches!(lines[*index].act, Act::Load(..));
        let most = lines.len().min(target + AHEAD);
        let end = (target..most).filter(is_load).nth(1);
        let at_hand = self.loaded.iter().flatten();
        let at_hand = at_hand.chain(&performance.waiting).chain(&performance.read);
        let mut rehearsal = Rehearsal {
            lines: lines[..end.unwrap_or(most)].to_vec(),
            entries,
            whole: at_hand.map(|read| (read.track.id, read.clone())).collect(),
            outlines: performance.outlines.clone(),
        };
        let sample_rate = self.remote.sample_rate();
        let going = cx.spawn(async move |view, cx| {
            let ready = rehearsal.go_to(target, sample_rate, &view, cx).await;
            view.update(cx, |view, cx| {
                if let Some(performance) = &mut view.performance {
                    performance.going = None;
                }
                match ready {
                    Ok(engine) => view.go_on_from(engine, rehearsal, cx),
                    Err(error) => view.report(error, cx),
                }
            })
            .ok();
        });
        if let Some(performance) = &mut self.performance {
            performance.going = Some((target, going));
        }
        cx.notify();
    }

    fn go_on_from(&mut self, engine: Engine, rehearsal: Rehearsal, cx: &mut Context<Self>) {
        let Some(performance) = &mut self.performance else {
            return;
        };
        performance.sent = rehearsal.lines.len();
        performance.performed = engine.snapshot().performed as usize;
        performance.is_ready = false;
        performance.begun = rehearsal.loads().count();
        performance.reading = None;
        performance.read = None;
        performance.waiting.clear();
        performance.shown.clear();
        self.loaded = [None, None];
        for (index, deck, entry) in rehearsal.loads() {
            let read = rehearsal.whole.get(&entry.id).cloned();
            if index < performance.performed {
                self.loaded[deck as usize] = read;
            } else {
                performance.waiting.extend(read);
            }
        }
        performance.outlines.extend(rehearsal.outlines);
        self.send(Command::Become(Box::new(engine)), cx);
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

    fn find_times(&mut self, performance: &Performance, cx: &mut Context<Self>) -> Task<()> {
        let mut rehearsal = Rehearsal {
            lines: performance.lines.clone(),
            entries: performance.tracks.clone().unwrap_or_default(),
            whole: HashMap::new(),
            outlines: performance.outlines.clone(),
        };
        let sample_rate = self.remote.sample_rate();
        cx.spawn(async move |view, cx| {
            // A track that cannot be read is reported when it is needed.
            let times = rehearsal.times(sample_rate, &view, cx).await;
            view.update(cx, |view, cx| {
                if let Some(performance) = &mut view.performance {
                    performance.times = times.unwrap_or_default();
                    performance.outlines.extend(rehearsal.outlines);
                    cx.notify();
                }
            })
            .ok();
        })
    }

    /// When the moment comes that a row of the text waits for, or, while it does, how long is left.
    pub(crate) fn time_beside(&self, row: usize) -> Option<SharedString> {
        let performance = self.performance.as_ref()?;
        let clock = |seconds: f64| {
            let seconds = seconds.max(0.0) as u64;
            format!("{}:{:02}", seconds / 60, seconds % 60)
        };
        if performance.going.is_none() && performance.row_now() == Some(row) {
            let remaining = performance.remaining(self.snapshot.waited)?;
            return Some(format!("-{}", clock(remaining)).into());
        }
        let moments = performance.moments.get(&row)?;
        let next = moments
            .iter()
            .find(|index| **index >= performance.performed);
        let time = performance.times.get(*next.or(moments.last())?)?;
        Some(clock(*time).into())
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
        let titles = lines.iter().filter_map(Line::title);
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
            .flex()
            .gap_4()
            .child(
                number(self.time_beside(row).unwrap_or_default())
                    .w(px(36.0))
                    .text_right(),
            )
            .child(text)
    }
}
