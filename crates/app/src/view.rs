use crate::{
    control::{Control, DeckControl, KEYMAP, KeyAction},
    theme, waveform,
};
use analysis::Analyzed;
use engine::{Band, Command, DeckCommand, DeckId, Snapshot};
use gpui::{
    AnyElement, Bounds, Context, Div, FocusHandle, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions, Pixels, Point, Render,
    ScrollStrategy, SharedString, Stateful, Subscription, Task, UniformListScrollHandle, Window,
    canvas, div, prelude::*, px, relative, uniform_list,
};
use host::Remote;
use library::{Entry, Library, Summary};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
};

const SILENT: f32 = 1e-3;

/// The whole window. Mixing state lives only in the engine: this sends commands and draws the
/// latest `Snapshot`.
pub struct DjView {
    remote: Remote,
    snapshot: Snapshot,
    library: Arc<Mutex<Library>>,
    entries: Vec<Entry>,
    selected: usize,
    loaded: [Option<Analyzed>; 2],
    loading: [Option<Task<()>>; 2],
    /// Replacing this cancels whatever the library was still working through.
    library_job: Task<()>,
    dragging: Option<Control>,
    bounds: Rc<RefCell<HashMap<Control, Bounds<Pixels>>>>,
    status: Option<SharedString>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    _deactivation: Subscription,
}

impl DjView {
    pub fn new(
        mut remote: Remote,
        library: Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut view = Self {
            snapshot: remote.snapshot(),
            remote,
            library: Arc::new(Mutex::new(library)),
            entries: Vec::new(),
            selected: 0,
            loaded: [None, None],
            loading: [None, None],
            library_job: Task::ready(()),
            dragging: None,
            bounds: Rc::default(),
            status: None,
            scroll: UniformListScrollHandle::new(),
            focus,
            _deactivation: cx.observe_window_activation(window, Self::release_held_keys),
        };
        view.refresh_entries();
        view
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn status(&self) -> Option<&str> {
        self.status.as_deref()
    }

    pub fn is_loading(&self) -> bool {
        self.loading.iter().any(Option::is_some)
    }

    /// Where a control was last drawn.
    pub fn bounds_of(&self, control: Control) -> Option<Bounds<Pixels>> {
        self.bounds.borrow().get(&control).copied()
    }

    pub fn report(&mut self, problem: impl Into<anyhow::Error>, cx: &mut Context<Self>) {
        self.status = Some(format!("{:#}", problem.into()).into());
        cx.notify();
    }

    pub fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.status = None;
        let library = self.library.clone();
        self.library_job = cx.spawn(async move |view, cx| {
            let scan = cx.background_spawn(async move { lock(&library).scan(&folder) });
            let scanned = scan.await;
            let pending = view.update(cx, |view, cx| {
                if let Err(error) = scanned {
                    view.report(error, cx);
                }
                view.refresh_entries();
                cx.notify();
                let unread = view.entries.iter().filter(|entry| entry.summary.is_none());
                unread.cloned().collect::<Vec<_>>()
            });
            for entry in pending.unwrap_or_default() {
                let analysis =
                    cx.background_spawn(async move { analysis::analyze(entry.id, &entry.path) });
                let analyzed = analysis.await;
                let updated = view.update(cx, |view, cx| match analyzed {
                    Ok(analyzed) => view.record(&analyzed, cx),
                    Err(error) => view.report(error, cx),
                });
                if updated.is_err() {
                    return;
                }
            }
        });
    }

    fn refresh_entries(&mut self) {
        match lock(&self.library).entries() {
            Ok(entries) => self.entries = entries,
            Err(error) => self.status = Some(format!("{error:#}").into()),
        }
        self.selected = self.selected.min(self.entries.len().saturating_sub(1));
    }

    fn record(&mut self, Analyzed { track, .. }: &Analyzed, cx: &mut Context<Self>) {
        let summary = Summary {
            seconds: track.len() / track.sample_rate,
            bpm: track.grid.as_ref().map(|grid| grid.bpm(track.sample_rate)),
        };
        let recorded = lock(&self.library).record(track.id, summary);
        if let Err(error) = recorded {
            self.report(error, cx);
        }
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == track.id) {
            entry.summary = Some(summary);
        }
        cx.notify();
    }

    fn load(&mut self, id: DeckId, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(self.selected).cloned() else {
            return;
        };
        self.status = None;
        self.loading[id as usize] = Some(cx.spawn(async move |view, cx| {
            let analysis =
                cx.background_spawn(async move { analysis::analyze(entry.id, &entry.path) });
            let analyzed = analysis.await;
            view.update(cx, |view, cx| {
                view.loading[id as usize] = None;
                match analyzed {
                    Ok(analyzed) => {
                        view.record(&analyzed, cx);
                        let track = analyzed.track.clone();
                        view.loaded[id as usize] = Some(analyzed);
                        view.send_deck(id, DeckCommand::Load(track), cx);
                    }
                    Err(error) => view.report(error, cx),
                }
            })
            .ok();
        }));
        cx.notify();
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        match self.remote.send(command) {
            Ok(()) => cx.notify(),
            Err(error) => self.report(error, cx),
        }
    }

    fn send_deck(&mut self, id: DeckId, command: DeckCommand, cx: &mut Context<Self>) {
        self.send(Command::Deck(id, command), cx);
    }

    fn press(&mut self, control: Control, cx: &mut Context<Self>) {
        match control {
            Control::Deck(id, DeckControl::Load) => self.load(id, cx),
            Control::Deck(id, DeckControl::Play) => self.send_deck(id, DeckCommand::TogglePlay, cx),
            Control::Deck(id, DeckControl::Cue) => self.send_deck(id, DeckCommand::Cue, cx),
            Control::Deck(id, DeckControl::Sync) => self.send_deck(id, DeckCommand::ToggleSync, cx),
            Control::Deck(id, DeckControl::Monitor) => {
                self.send_deck(id, DeckCommand::ToggleMonitor, cx);
            }
            Control::Row(index) => {
                self.selected = index;
                cx.notify();
            }
            _ => {}
        }
    }

    fn slide(&mut self, control: Control, fraction: f32, cx: &mut Context<Self>) {
        if let Some(command) = control.slide(fraction, &self.snapshot) {
            self.send(command, cx);
        }
    }

    fn slide_to(&mut self, control: Control, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(bounds) = self.bounds_of(control) else {
            return;
        };
        let fraction = if control.is_horizontal() {
            (pointer.x - bounds.left()) / bounds.size.width
        } else {
            (bounds.bottom() - pointer.y) / bounds.size.height
        };
        self.slide(control, fraction, cx);
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let Some(action) = key_action(&stroke.key, stroke.modifiers.platform) else {
            return;
        };
        if event.is_held && !matches!(action, KeyAction::MoveSelection(_)) {
            return;
        }
        match action {
            KeyAction::Press(control) => self.press(control, cx),
            KeyAction::Nudge(id, amount) => self.send_deck(id, DeckCommand::Nudge(amount), cx),
            KeyAction::JumpBeats(id, beats) => {
                self.send_deck(id, DeckCommand::JumpBeats(beats), cx);
            }
            KeyAction::Crossfade(position) => self.slide(Control::Crossfader, position, cx),
            KeyAction::MoveSelection(rows) => {
                let last = self.entries.len().saturating_sub(1);
                self.selected = self.selected.saturating_add_signed(rows).min(last);
                self.scroll
                    .scroll_to_item(self.selected, ScrollStrategy::Nearest);
                cx.notify();
            }
            KeyAction::OpenFolder => self.choose_folder(cx),
        }
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(KeyAction::Nudge(id, _)) = key_action(&event.keystroke.key, false) {
            self.send_deck(id, DeckCommand::Nudge(0.0), cx);
        }
    }

    /// The system does not report keys released while another window has focus.
    fn release_held_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_active() {
            for id in DeckId::ALL {
                if self.snapshot.deck(id).nudge != 0.0 {
                    self.send_deck(id, DeckCommand::Nudge(0.0), cx);
                }
            }
        }
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose Music Folder".into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(mut folders))) = chosen.await
                && let Some(folder) = folders.pop()
            {
                view.update(cx, |view, cx| view.open_folder(folder, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragging = None;
        }
        if let Some(control) = self.dragging {
            self.slide_to(control, event.position, cx);
        }
    }

    /// Remembers where `control` is drawn, for dragging and for `dj`.
    fn locate(&self, control: Control) -> impl IntoElement + use<> {
        let bounds = self.bounds.clone();
        canvas(
            move |area, _, _| {
                bounds.borrow_mut().insert(control, area);
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn area(&self, control: Control) -> Stateful<Div> {
        div()
            .id(SharedString::from(control.to_string()))
            .relative()
            .child(self.locate(control))
    }

    fn button(
        &self,
        control: Control,
        label: &'static str,
        lit: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let Control::Deck(id, _) = control else {
            unreachable!("only decks have buttons");
        };
        let accent = theme::accent(id);
        self.area(control)
            .flex_1()
            .h(px(34.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .text_size(px(12.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .bg(if lit { accent } else { theme::raised() })
            .text_color(if lit {
                theme::background()
            } else {
                theme::text()
            })
            .hover(|style| style.opacity(0.85))
            .child(label)
            .on_click(cx.listener(move |view, _, _, cx| view.press(control, cx)))
    }

    fn slider_area(&self, control: Control, cx: &mut Context<Self>) -> Stateful<Div> {
        self.area(control).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                match control.resting_fraction() {
                    Some(rest) if event.click_count == 2 => view.slide(control, rest, cx),
                    _ => {
                        view.dragging = Some(control);
                        view.slide_to(control, event.position, cx);
                    }
                }
            }),
        )
    }

    fn slider(
        &self,
        control: Control,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let fraction = control.fraction(&self.snapshot).unwrap_or_default();
        let handle = div().absolute().rounded_sm().bg(theme::text());
        let groove = div().absolute().rounded_sm().bg(theme::raised());
        let area = self.slider_area(control, cx);
        let track = if control.is_horizontal() {
            area.w_full()
                .h(px(24.0))
                .child(groove.top(px(10.0)).h(px(4.0)).w_full())
                .child(
                    handle
                        .left(relative(fraction))
                        .ml(px(-5.0))
                        .w(px(10.0))
                        .h_full(),
                )
        } else {
            area.w(px(24.0))
                .flex_1()
                .child(groove.left(px(10.0)).w(px(4.0)).h_full())
                .child(
                    handle
                        .top(relative(1.0 - fraction))
                        .mt(px(-5.0))
                        .h(px(10.0))
                        .w_full(),
                )
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .when(control.is_horizontal(), |column| column.w_full())
            .when(!control.is_horizontal(), |column| column.h_full())
            .child(track)
            .child(caption(label))
    }

    fn deck_panel(&self, id: DeckId, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let deck = *self.snapshot.deck(id);
        let at = |control| Control::Deck(id, control);
        let loaded = self.loaded(id);
        let title = match deck.track {
            _ if self.loading[id as usize].is_some() => "Loading…".into(),
            Some(track) => self
                .entries
                .iter()
                .find(|entry| entry.id == track)
                .map_or_else(SharedString::default, |entry| entry.title.clone().into()),
            None => "No track".into(),
        };
        let bpm = deck.bpm.map_or("–".into(), |bpm| format!("{bpm:.2}"));
        panel()
            .flex_1()
            .min_w_0()
            .flex()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_baseline()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                number(bpm)
                                    .text_size(px(26.0))
                                    .text_color(theme::accent(id)),
                            ),
                    )
                    .child(
                        self.slider_area(at(DeckControl::Overview), cx)
                            .flex_1()
                            .overflow_hidden()
                            .rounded_md()
                            .bg(theme::background())
                            .child(waveform::overview(id, deck, loaded)),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_color(theme::muted())
                            .child(number(clock(deck.position)))
                            .child(number(format!("{:+.2}%", (deck.tempo - 1.0) * 100.0)))
                            .child(number(format!("-{}", clock(deck.duration - deck.position)))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(self.button(at(DeckControl::Load), "LOAD", false, cx))
                            .child(self.button(at(DeckControl::Cue), "CUE", false, cx))
                            .child(self.button(at(DeckControl::Play), "PLAY", deck.playing, cx))
                            .child(self.button(at(DeckControl::Sync), "SYNC", deck.synced, cx)),
                    ),
            )
            .child(self.slider(at(DeckControl::Tempo), "TEMPO", cx))
    }

    fn channel(&self, id: DeckId, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let deck = self.snapshot.deck(id);
        let at = |control| Control::Deck(id, control);
        let sliders = [
            (DeckControl::Trim, "TRIM"),
            (DeckControl::Eq(Band::High), "HIGH"),
            (DeckControl::Eq(Band::Mid), "MID"),
            (DeckControl::Eq(Band::Low), "LOW"),
            (DeckControl::Fader, "LEVEL"),
        ];
        let meter = div()
            .w(px(6.0))
            .h_full()
            .flex()
            .flex_col()
            .justify_end()
            .rounded_sm()
            .bg(theme::raised())
            .child(
                div()
                    .w_full()
                    .h(relative(deck.peak.min(1.0)))
                    .rounded_sm()
                    .bg(if deck.peak > 1.0 {
                        theme::warning()
                    } else {
                        theme::accent(id)
                    }),
            );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .gap_3()
                    .children(sliders.map(|(control, label)| self.slider(at(control), label, cx)))
                    .child(meter),
            )
            .child(div().flex().child(self.button(
                at(DeckControl::Monitor),
                "HEADPHONES",
                deck.monitor,
                cx,
            )))
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let entry = &self.entries[index];
        let (bpm, length) = match entry.summary {
            Some(summary) => (
                summary.bpm.map_or("–".into(), |bpm| format!("{bpm:.1}")),
                clock(summary.seconds),
            ),
            None => ("…".into(), "…".into()),
        };
        let decks = DeckId::ALL
            .into_iter()
            .filter(|&id| self.snapshot.deck(id).track == Some(entry.id));
        let control = Control::Row(index);
        self.area(control)
            .h(px(30.0))
            .w_full()
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded_md()
            .when(index == self.selected, |row| row.bg(theme::raised()))
            .child(div().flex_1().truncate().child(entry.title.clone()))
            .children(decks.map(|id| div().size(px(8.0)).rounded_full().bg(theme::accent(id))))
            .child(number(bpm).w(px(60.0)).text_right())
            .child(
                number(length)
                    .w(px(60.0))
                    .text_right()
                    .text_color(theme::muted()),
            )
            .on_click(cx.listener(move |view, _, _, cx| view.press(control, cx)))
            .into_any_element()
    }

    fn library_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = uniform_list(
            "library",
            self.entries.len(),
            cx.processor(|view, rows: std::ops::Range<usize>, _, cx| {
                rows.map(|index| view.row(index, cx)).collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let empty = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme::muted())
            .child("Press Cmd-O to choose a music folder");
        panel()
            .flex_1()
            .min_h_0()
            .map(|panel| match self.entries.is_empty() {
                true => panel.child(empty),
                false => panel.child(list),
            })
    }

    /// `None` until the engine has the track, so the waveform and playhead always agree.
    fn loaded(&self, id: DeckId) -> Option<Analyzed> {
        let playing = self.snapshot.deck(id).track;
        self.loaded[id as usize]
            .clone()
            .filter(|loaded| Some(loaded.track.id) == playing)
    }
}

impl Render for DjView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.snapshot = self.remote.snapshot();
        self.bounds.borrow_mut().clear();
        let moving = self
            .snapshot
            .decks
            .iter()
            .any(|deck| deck.playing || deck.peak > SILENT);
        if moving || !self.remote.is_settled() {
            window.request_animation_frame();
        }

        let waveforms = DeckId::ALL.map(|id| {
            let deck = *self.snapshot.deck(id);
            div()
                .h(px(110.0))
                .w_full()
                .overflow_hidden()
                .bg(theme::panel())
                .child(waveform::scrolling(id, deck, self.loaded(id)))
        });
        div()
            .id("dj")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _: &MouseUpEvent, _, _| view.dragging = None),
            )
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .bg(theme::background())
            .text_color(theme::text())
            .text_size(px(14.0))
            .font_family(theme::TEXT_FONT)
            .child(div().flex().flex_col().gap(px(2.0)).children(waveforms))
            .child(
                div()
                    .h(px(270.0))
                    .flex()
                    .gap_2()
                    .child(self.deck_panel(DeckId::A, cx))
                    .child(
                        panel()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .flex()
                                    .gap_6()
                                    .child(self.channel(DeckId::A, cx))
                                    .child(self.channel(DeckId::B, cx)),
                            )
                            .child(self.slider(Control::Crossfader, "CROSSFADER", cx)),
                    )
                    .child(self.deck_panel(DeckId::B, cx)),
            )
            .child(self.library_panel(cx))
            .children(self.status.clone().map(|status| {
                div()
                    .px_3()
                    .py_1()
                    .text_color(theme::warning())
                    .child(status)
            }))
    }
}

fn lock(library: &Mutex<Library>) -> std::sync::MutexGuard<'_, Library> {
    library.lock().unwrap_or_else(PoisonError::into_inner)
}

fn key_action(key: &str, command: bool) -> Option<KeyAction> {
    KEYMAP
        .iter()
        .find(|(name, _)| match name.strip_prefix("cmd-") {
            Some(name) => command && name == key,
            None => !command && *name == key,
        })
        .map(|(_, action)| *action)
}

fn panel() -> Div {
    div().p_3().rounded_lg().bg(theme::panel())
}

fn caption(label: &'static str) -> Div {
    div()
        .text_size(px(10.0))
        .text_color(theme::muted())
        .child(label)
}

fn number(value: impl Into<SharedString>) -> Div {
    div().font_family(theme::NUMBER_FONT).child(value.into())
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    let minutes = (seconds / 60.0).floor();
    format!(
        "{minutes:.0}:{:04.1}",
        ((seconds - minutes * 60.0) * 10.0).floor() / 10.0
    )
}
