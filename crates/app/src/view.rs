use crate::{
    Bus, Control, DeckControl,
    deck::cue_label,
    keys::{self, KeyAction},
    layout::{BETWEEN_STRIPS, Edge, GAP, Layout},
    outputs::Outputs,
    performance::Performance,
    settings::Settings,
    theme, waveform,
    widgets::HANDLE,
};
use analysis::Analyzed;
use engine::{Command, DeckCommand, DeckId, Pace, Snapshot, Step, TrackId};
use gpui::{
    Bounds, Context, FocusHandle, KeyDownEvent, KeyUpEvent, MouseButton, MouseMoveEvent,
    MouseUpEvent, PathPromptOptions, Pixels, Point, Render, ScrollEvent, ScrollStrategy,
    SharedString, Size, Subscription, Task, TouchPhase, UniformListScrollHandle, Window, actions,
    canvas, div, point, prelude::*, px,
};
use host::{Audio, Remote};
use library::{Entry, Library, Summary};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

actions!(open_dj, [OpenFolder, OpenMix]);

const JUMP_BEATS: f64 = 4.0;
const LOOP_BEATS: f64 = 4.0;
const ROLL_BEATS: f64 = 0.5;
const SILENT: f32 = 1e-3;
const STATUS_SECONDS: u64 = 8;
/// How many tracks are read at once. Each is held in memory, decoded, while it is.
const READERS: usize = 3;

/// What the interface stands on.
pub struct Parts {
    pub remote: Remote,
    pub audio: Arc<dyn Audio>,
    pub library: Library,
    pub settings_path: PathBuf,
}

/// What the pressed mouse button took hold of.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Grip {
    Button(Control),
    Slider {
        control: Control,
        /// From the pointer to the slider's handle.
        offset: f32,
    },
    Waveform {
        id: DeckId,
        at: Pixels,
        /// Until the pointer moves this may only be a click, and the music goes on.
        moving: bool,
    },
    Edge {
        edge: Edge,
        /// From the pointer to the middle of the edge.
        offset: f32,
    },
}

/// A slider or a track under the trackpad, while its key is down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ride {
    pub(crate) control: Control,
    /// Where the fingers have put it, once they move. They can move several times between snapshots.
    fraction: Option<f32>,
    /// Whether this is a track that the fingers have taken hold of.
    pulling: bool,
    /// Whether the fingers have moved it at all. If not, its key may only have been tapped.
    moved: bool,
    since: Instant,
}

/// Fingers on the trackpad.
#[derive(Clone, Copy, Debug, Default)]
struct Touch {
    /// How far they have gone without it being clear which way.
    unclear: Point<Pixels>,
    sideways: Option<bool>,
}

impl Touch {
    /// Keeps to the way the fingers first go, so that a crooked slide does one thing.
    fn along_one_axis(&mut self, moved: Point<Pixels>) -> Point<Pixels> {
        const CLEAR: Pixels = px(4.0);

        let mut moved = moved;
        if self.sideways.is_none() {
            self.unclear += moved;
            moved = self.unclear;
            if moved.x.abs().max(moved.y.abs()) >= CLEAR {
                self.sideways = Some(moved.x.abs() > moved.y.abs());
            }
        }
        match self.sideways {
            Some(true) => point(moved.x, px(0.0)),
            Some(false) => point(px(0.0), moved.y),
            None => Point::default(),
        }
    }
}

/// The whole window. Mixing state lives only in the engine: this sends commands and draws the
/// latest `Snapshot`.
pub struct DjView {
    pub(crate) remote: Remote,
    pub(crate) snapshot: Snapshot,
    /// Used only on background threads.
    library: Arc<Mutex<Library>>,
    pub(crate) entries: Vec<Entry>,
    pub(crate) selected: usize,
    /// How many tracks are still to be read.
    pub(crate) unread: usize,
    pub(crate) loaded: [Option<Analyzed>; 2],
    loading: [Option<Task<()>>; 2],
    /// Replacing these cancels whatever the library was still working through.
    library_jobs: Vec<Task<()>>,
    /// Looking for what is in a folder, so `entries` are out of date.
    pub(crate) is_scanning: bool,
    /// The mix being performed.
    pub(crate) performance: Option<Performance>,
    pub(crate) outputs: Outputs,
    settings_path: PathBuf,
    saving: Task<()>,
    pub(crate) layout: Layout,
    /// As last drawn.
    pub(crate) window_size: Size<Pixels>,
    pub(crate) menu: Option<Bus>,
    pub(crate) hovered: Option<Control>,
    /// The library row under the pointer.
    pub(crate) pointed_row: Option<usize>,
    pub(crate) grip: Option<Grip>,
    pub(crate) rides: Vec<Ride>,
    /// The key being held that changes what others do.
    pub(crate) chord: Option<&'static str>,
    /// How far fingers have gone towards the next library row, while they move the selection.
    browsing: Option<Pixels>,
    /// The last slider whose key went down, and when, until fingers move it.
    tapped: Option<(Control, Instant)>,
    /// `None` once the fingers leave, though the trackpad goes on reporting movement.
    touch: Option<Touch>,
    /// How far along the overview under the pointer it is.
    pub(crate) pointed: f32,
    pub(crate) bounds: Rc<RefCell<HashMap<Control, Bounds<Pixels>>>>,
    pub(crate) status: Option<SharedString>,
    status_timer: Task<()>,
    pub(crate) scroll: UniformListScrollHandle,
    focus: FocusHandle,
    _deactivation: Subscription,
}

/// What is on screen, for drawing it and for `dj`.
impl DjView {
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Every control on screen.
    pub fn controls(&self) -> Vec<Control> {
        self.bounds.borrow().keys().copied().collect()
    }

    /// The words on a control whose words change.
    pub fn label(&self, control: Control) -> Option<SharedString> {
        match control {
            Control::Deck(id, DeckControl::Panel) => Some(match self.snapshot.deck(id).track {
                _ if self.is_loading_deck(id) => "Loading…".into(),
                Some(track) => self.title_of(track),
                None => "Drag a track here".into(),
            }),
            Control::Deck(id, DeckControl::Cue) => {
                Some(cue_label(self.snapshot.deck(id).cue_action).into())
            }
            Control::Output(bus) => Some(self.outputs.current(bus)),
            Control::Choice(index) => {
                let choice = self.outputs.choices(self.menu?).into_iter().nth(index);
                choice.map(|choice| choice.label)
            }
            Control::Line(number) => self.time_beside(number.checked_sub(1)?),
            Control::Row(index) => {
                let entry = self.entries.get(index);
                entry.map(|entry| entry.title.clone().into())
            }
            _ => None,
        }
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.entries.get(self.selected)
    }

    /// The line above the library: a problem, or else how many tracks there are.
    pub fn message(&self) -> SharedString {
        match (&self.status, self.unread, self.entries.len()) {
            (Some(status), _, _) => status.clone(),
            (None, 0, 0) => "".into(),
            (None, 0, 1) => "1 track".into(),
            (None, 0, count) => format!("{count} tracks").into(),
            (None, unread, _) => format!("Reading {unread} more…").into(),
        }
    }

    /// What went wrong lately.
    pub fn problem(&self) -> Option<SharedString> {
        self.status.clone()
    }

    /// Whether a control is out of sight because its panel is closed.
    pub fn is_closed(&self, control: Control) -> bool {
        let panels = self.panels();
        match control {
            Control::StopMix => !self.is_showing_mix(),
            Control::Line(_) => !panels.library_open || !self.is_showing_mix(),
            Control::Row(_) | Control::Deck(_, DeckControl::Load) => {
                !panels.library_open || self.is_showing_mix()
            }
            Control::Deck(_, DeckControl::Waveform) => panels.strip == 0.0,
            Control::Crossfader
            | Control::Deck(
                _,
                DeckControl::Monitor
                | DeckControl::Trim
                | DeckControl::Eq(_)
                | DeckControl::Filter
                | DeckControl::Echo
                | DeckControl::Fader,
            ) => panels.mixer == 0.0,
            _ => false,
        }
    }

    /// Where a control was last drawn.
    pub fn bounds_of(&self, control: Control) -> Option<Bounds<Pixels>> {
        self.bounds.borrow().get(&control).copied()
    }
}

impl DjView {
    pub fn new(parts: Parts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let Parts {
            mut remote,
            audio,
            library,
            settings_path,
        } = parts;
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let entries = library.entries();
        let settings = Settings::load(&settings_path);
        let mut view = Self {
            snapshot: remote.snapshot(),
            remote,
            library: Arc::new(Mutex::new(library)),
            entries: Vec::new(),
            selected: 0,
            unread: 0,
            loaded: [None, None],
            loading: [None, None],
            library_jobs: Vec::new(),
            is_scanning: false,
            performance: None,
            outputs: Outputs::new(audio, settings.outputs),
            settings_path,
            saving: Task::ready(()),
            layout: settings.layout,
            window_size: window.viewport_size(),
            menu: None,
            hovered: None,
            pointed_row: None,
            grip: None,
            rides: Vec::new(),
            chord: None,
            browsing: None,
            tapped: None,
            touch: None,
            pointed: 0.0,
            bounds: Rc::default(),
            status: None,
            status_timer: Task::ready(()),
            scroll: UniformListScrollHandle::new(),
            focus,
            _deactivation: cx.observe_window_activation(window, |view, window, cx| {
                // The system does not report keys or buttons released while another window has focus.
                if !window.is_window_active() {
                    view.let_go(cx);
                    view.chord = None;
                    view.browsing = None;
                    while let Some(ride) = view.rides.last() {
                        view.end_ride(ride.control, cx);
                    }
                    for id in DeckId::ALL {
                        view.lift(Control::Deck(id, DeckControl::Cue), cx);
                    }
                }
            }),
        };
        match entries {
            Ok(entries) => view.entries = entries,
            Err(error) => view.report(error, cx),
        }
        view.watch_outputs(cx);
        view
    }

    /// Tells the user something went wrong, for a while.
    pub(crate) fn report(&mut self, problem: impl Into<anyhow::Error>, cx: &mut Context<Self>) {
        self.status = Some(format!("{:#}", problem.into()).into());
        self.status_timer = cx.spawn(async move |view, cx| {
            let wait = Duration::from_secs(STATUS_SECONDS);
            cx.background_executor().timer(wait).await;
            view.update(cx, |view, cx| {
                view.status = None;
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// One save at a time, so that the latest is the one that lasts.
    pub(crate) fn save_settings(&mut self, cx: &mut Context<Self>) {
        let settings = Settings {
            outputs: self.outputs.wanted().clone(),
            layout: self.layout,
        };
        let path = self.settings_path.clone();
        let before = std::mem::replace(&mut self.saving, Task::ready(()));
        self.saving = cx.background_spawn(async move {
            before.await;
            settings.save(&path).ok();
        });
    }

    pub(crate) fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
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

    /// Shows what is in `folder` at once, then reads whatever is new.
    pub fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.status = None;
        self.unread = 0;
        self.is_scanning = true;
        let library = self.library.clone();
        let scan = cx.background_spawn(async move {
            let files = library::find(&folder)?;
            let mut library = lock(&library);
            library.replace(&files)?;
            library.entries()
        });
        self.library_jobs = vec![cx.spawn(async move |view, cx| {
            let entries = scan.await;
            view.update(cx, |view, cx| {
                view.is_scanning = false;
                match entries {
                    Ok(entries) => view.show_entries(entries, cx),
                    Err(error) => view.report(error, cx),
                }
                view.advance_performance(cx);
            })
            .ok();
        })];
    }

    fn show_entries(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        let mut unread = entries.clone();
        unread.retain(|entry| entry.summary.is_none());
        self.unread = unread.len();
        self.entries = entries;
        self.selected = self.selected.min(self.entries.len().saturating_sub(1));

        let queue = Rc::new(RefCell::new(unread.into_iter()));
        let reader = |_| {
            let (queue, library) = (queue.clone(), self.library.clone());
            cx.spawn(async move |view, cx| {
                while let Some(entry) = { queue.borrow_mut().next() } {
                    let library = library.clone();
                    let read = cx.background_spawn(async move {
                        let analyzed = analysis::analyze(entry.id, &entry.path)?;
                        record(&library, &analyzed)
                    });
                    let read = read.await;
                    let shown = view.update(cx, |view, cx| {
                        view.unread -= 1;
                        match read {
                            Ok((track, summary)) => view.show_summary(track, summary, cx),
                            Err(error) => view.report(error, cx),
                        }
                    });
                    if shown.is_err() {
                        return;
                    }
                }
            })
        };
        // The scan that led here is the first of these jobs, and is still running.
        self.library_jobs.extend((0..READERS).map(reader));
        cx.notify();
    }

    pub(crate) fn show_summary(
        &mut self,
        track: TrackId,
        summary: Summary,
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == track) {
            entry.summary = Some(summary);
        }
        cx.notify();
    }

    pub(crate) fn load(&mut self, id: DeckId, entry: Entry, cx: &mut Context<Self>) {
        self.status = None;
        let read = self.read_track(entry, cx);
        self.loading[id as usize] = Some(cx.spawn(async move |view, cx| {
            let read = read.await;
            view.update(cx, |view, cx| {
                view.loading[id as usize] = None;
                match read {
                    Ok((analyzed, track, summary)) => {
                        view.show_summary(track, summary, cx);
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

    /// Decodes a track, and learns what there is to know about it.
    pub(crate) fn read_track(
        &self,
        entry: Entry,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<(Analyzed, TrackId, Summary)>> {
        let library = self.library.clone();
        cx.background_spawn(async move {
            let analyzed = analysis::analyze(entry.id, &entry.path)?;
            let (track, summary) = record(&library, &analyzed)?;
            Ok((analyzed, track, summary))
        })
    }

    fn load_selected(&mut self, id: DeckId, cx: &mut Context<Self>) {
        if let Some(entry) = self.selected().cloned() {
            self.load(id, entry, cx);
        }
    }

    pub(crate) fn load_on_free_deck(&mut self, cx: &mut Context<Self>) {
        let free = |id: &DeckId| !self.snapshot.deck(*id).playing && !self.is_loading_deck(*id);
        let empty = |id: &DeckId| free(id) && self.snapshot.deck(*id).track.is_none();
        let decks = DeckId::ALL;
        match decks
            .into_iter()
            .find(empty)
            .or(decks.into_iter().find(free))
        {
            Some(id) => self.load_selected(id, cx),
            None => self.report(anyhow::anyhow!("Both decks are playing"), cx),
        }
    }

    pub(crate) fn is_loading_deck(&self, id: DeckId) -> bool {
        self.loading[id as usize].is_some()
    }

    /// `None` until the engine has the track, so the waveform and playhead always agree.
    pub(crate) fn loaded(&self, id: DeckId) -> Option<Analyzed> {
        let playing = self.snapshot.deck(id).track;
        self.loaded[id as usize]
            .clone()
            .filter(|loaded| Some(loaded.track.id) == playing)
    }

    pub(crate) fn title_of(&self, track: TrackId) -> SharedString {
        let entry = self.entries.iter().find(|entry| entry.id == track);
        entry.map_or_else(SharedString::default, |entry| entry.title.clone().into())
    }

    pub(crate) fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        match self.remote.send(command) {
            Ok(()) => cx.notify(),
            Err(error) => self.report(error, cx),
        }
    }

    fn send_deck(&mut self, id: DeckId, command: DeckCommand, cx: &mut Context<Self>) {
        self.send(Command::Deck(id, command), cx);
    }

    pub(crate) fn press(&mut self, control: Control, cx: &mut Context<Self>) {
        match control {
            Control::Deck(id, DeckControl::Load) => self.load_selected(id, cx),
            Control::Deck(id, DeckControl::Play) => self.send_deck(id, DeckCommand::TogglePlay, cx),
            Control::Deck(id, DeckControl::Cue) => self.send_deck(id, DeckCommand::Cue, cx),
            Control::Deck(id, DeckControl::Sync) => self.send_deck(id, DeckCommand::ToggleSync, cx),
            Control::Deck(id, DeckControl::Monitor) => {
                if !self.snapshot.deck(id).monitor && !self.outputs.has_headphones() {
                    self.menu = Some(Bus::Headphones);
                    self.report(
                        anyhow::anyhow!("Choose a headphone output to hear this deck in"),
                        cx,
                    );
                } else {
                    self.menu = None;
                }
                self.send_deck(id, DeckCommand::ToggleMonitor, cx);
            }
            Control::Deck(id, DeckControl::Loop) => {
                let looping = self.snapshot.deck(id).looping.is_some();
                let beats = (!looping).then_some(LOOP_BEATS);
                self.send_deck(id, DeckCommand::Loop(beats), cx);
            }
            Control::Line(number) => self.go_to_line(number, cx),
            Control::Row(index) => {
                self.selected = index;
                cx.notify();
            }
            _ => {}
        }
    }

    /// Ends a press, by mouse or key.
    fn lift(&mut self, control: Control, cx: &mut Context<Self>) {
        match control {
            Control::Deck(id, DeckControl::Cue) => self.send_deck(id, DeckCommand::ReleaseCue, cx),
            Control::Deck(id, DeckControl::Loop) => self.send_deck(id, DeckCommand::Roll(None), cx),
            _ => {}
        }
    }

    pub(crate) fn slide(&mut self, control: Control, fraction: f32, cx: &mut Context<Self>) {
        if let Some(command) = control.slide(fraction, &self.snapshot) {
            self.send(command, cx);
        }
    }

    /// What a slider's handle travels along, end to end.
    fn travel(&self, control: Control) -> Option<Bounds<Pixels>> {
        let bounds = self.bounds_of(control)?;
        let has_handle = control.resting_fraction().is_some();
        let margin = if has_handle {
            px(HANDLE / 2.0)
        } else {
            px(0.0)
        };
        Some(match control.is_horizontal() {
            true => Bounds::from_corners(
                bounds.origin + point(margin, px(0.0)),
                bounds.bottom_right() - point(margin, px(0.0)),
            ),
            false => Bounds::from_corners(
                bounds.origin + point(px(0.0), margin),
                bounds.bottom_right() - point(px(0.0), margin),
            ),
        })
    }

    /// Where the pointer must be to move a slider to `fraction`.
    pub fn point_on(&self, control: Control, fraction: f32) -> Option<Point<Pixels>> {
        let travel = self.travel(control)?;
        Some(match control.is_horizontal() {
            true => point(
                travel.left() + travel.size.width * fraction,
                travel.center().y,
            ),
            false => point(
                travel.center().x,
                travel.bottom() - travel.size.height * fraction,
            ),
        })
    }

    /// The pointer's place along a slider, and how long the slider is.
    fn fraction_at(&self, control: Control, pointer: Point<Pixels>) -> Option<(f32, Pixels)> {
        let travel = self.travel(control)?;
        Some(match control.is_horizontal() {
            true => (
                (pointer.x - travel.left()) / travel.size.width,
                travel.size.width,
            ),
            false => (
                (travel.bottom() - pointer.y) / travel.size.height,
                travel.size.height,
            ),
        })
    }

    /// Takes hold of a slider's handle where it is, or brings the handle to the pointer.
    pub(crate) fn grip_slider(
        &mut self,
        control: Control,
        pointer: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some((along, length)) = self.fraction_at(control, pointer) else {
            return;
        };
        let current = control.fraction(&self.snapshot).unwrap_or(along);
        let has_handle = control.resting_fraction().is_some();
        let on_handle = has_handle && length * (current - along).abs() <= px(HANDLE / 2.0 + 1.0);
        let offset = if on_handle { current - along } else { 0.0 };
        self.grip = Some(Grip::Slider { control, offset });
        if !on_handle {
            self.slide(control, along, cx);
        }
        cx.notify();
    }

    pub(crate) fn grip_waveform(&mut self, id: DeckId, pointer: Point<Pixels>) {
        self.grip = Some(Grip::Waveform {
            id,
            at: pointer.x,
            moving: false,
        });
    }

    fn seconds_per_pixel(&self, id: DeckId) -> f64 {
        // As wide as the waveform is inside its border, even while it is closed.
        let width = self.window_size.width - px(2.0 * GAP + 2.0);
        waveform::visible_seconds(self.snapshot.deck(id)) / f64::from(width)
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        const CLICK_SLOP: Pixels = px(3.0);
        if self.grip.is_some() && event.pressed_button != Some(MouseButton::Left) {
            self.let_go(cx);
        }
        match self.grip {
            Some(Grip::Slider { control, offset }) => {
                if let Some((along, _)) = self.fraction_at(control, event.position) {
                    self.slide(control, along + offset, cx);
                }
            }
            Some(Grip::Waveform { id, at, moving }) => {
                let distance = event.position.x - at;
                if !moving && distance.abs() < CLICK_SLOP {
                    return;
                }
                if !moving {
                    self.send_deck(id, DeckCommand::Grab, cx);
                }
                let seconds = -f64::from(distance) * self.seconds_per_pixel(id);
                self.send_deck(id, DeckCommand::Drag(seconds), cx);
                self.grip = Some(Grip::Waveform {
                    id,
                    at: event.position.x,
                    moving: true,
                });
            }
            Some(Grip::Edge { edge, offset }) => {
                self.pull_edge(edge, offset, event.position, cx);
            }
            Some(Grip::Button(_)) | None => {}
        }
    }

    fn mouse_released(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(Grip::Waveform {
            id, moving: false, ..
        }) = self.grip
            && let Some(bounds) = self.bounds_of(Control::Deck(id, DeckControl::Waveform))
        {
            let ahead = f64::from(event.position.x - bounds.center().x);
            let target = self.snapshot.deck(id).position + ahead * self.seconds_per_pixel(id);
            self.send_deck(id, DeckCommand::SeekSeconds(target), cx);
        }
        self.let_go(cx);
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        match self.grip {
            Some(Grip::Waveform {
                id, moving: true, ..
            }) => self.send_deck(id, DeckCommand::Release, cx),
            Some(Grip::Button(control)) => self.lift(control, cx),
            Some(Grip::Edge { .. }) => self.save_settings(cx),
            _ => {}
        }
        if self.grip.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn point_at(
        &mut self,
        overview: Control,
        pointer: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if let Some((along, _)) = self.fraction_at(overview, pointer) {
            self.pointed = along.clamp(0.0, 1.0);
            cx.notify();
        }
    }

    /// The time in the track under the pointer, while it is over a deck's overview.
    pub(crate) fn pointed_time(&self, id: DeckId) -> Option<f64> {
        let overview = Control::Deck(id, DeckControl::Overview);
        let deck = self.snapshot.deck(id);
        if self.hovered != Some(overview) || self.grip.is_some() || deck.track.is_none() {
            return None;
        }
        Some(f64::from(self.pointed) * deck.duration)
    }

    /// Moves whatever is ridden. Returns whether the movement was meant for it.
    fn swiped(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        /// How far fingers move a slider from end to end.
        const TRAVEL: Pixels = px(400.0);
        const FINE: f32 = 0.25;
        const ROW: f32 = 24.0;

        match event.touch_phase {
            TouchPhase::Started => self.touch = Some(Touch::default()),
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.touch = None;
                for index in 0..self.rides.len() {
                    self.stop_pulling(index, cx);
                }
            }
            TouchPhase::Moved => {}
        }
        if let Some(gone) = &mut self.browsing {
            if self.touch.is_some() {
                *gone += event.delta.pixel_delta(px(0.0)).y;
                let rows = (*gone / px(ROW)).trunc();
                *gone -= px(rows * ROW);
                self.move_selection(rows as isize, cx);
            }
            return true;
        }
        if self.rides.is_empty() {
            return false;
        }
        let Some(touch) = &mut self.touch else {
            return true;
        };
        let mut moved = event.delta.pixel_delta(px(0.0));
        if self.rides.len() > 1 {
            moved = touch.along_one_axis(moved);
        }
        if event.modifiers.shift {
            moved *= FINE;
        }
        // Fingers push the page, as macOS does unless told otherwise, so up is negative.
        let (right, up) = (moved.x / TRAVEL, -moved.y / TRAVEL);
        let trading = right != 0.0
            && matches!(
                self.rides.as_slice(),
                [one, other] if one.control.trades_with(other.control)
            );
        let count = self.rides.len();
        for index in 0..count {
            let Ride {
                control, fraction, ..
            } = self.rides[index];
            let distance = match control {
                Control::Crossfader | Control::Deck(_, DeckControl::Waveform) => right,
                Control::Deck(DeckId::A, _) if trading => -right,
                _ if trading => right,
                _ => up,
            };
            if distance == 0.0 {
                continue;
            }
            self.tapped = None;
            self.rides[index].moved = true;
            if let Control::Deck(id, DeckControl::Waveform) = control {
                self.move_track(id, index, moved.x, cx);
                continue;
            }
            // Its tempo comes from the other deck, which is moving too.
            if let Control::Deck(id, DeckControl::Tempo) = control
                && self.snapshot.deck(id).synced
                && count > 1
            {
                let leader = Control::Deck(id.other(), DeckControl::Tempo);
                if self.rides.iter().any(|ride| ride.control == leader) {
                    continue;
                }
            }
            let Some(from) = fraction.or_else(|| control.fraction(&self.snapshot)) else {
                continue;
            };
            // A trade gives back what was taken away, and does not boost.
            let most = match control.resting_fraction() {
                Some(rest) if trading => from.max(rest),
                _ => 1.0,
            };
            let fraction = (from + distance).clamp(0.0, most);
            self.rides[index].fraction = Some(fraction);
            self.slide(control, fraction, cx);
        }
        true
    }

    /// The waveform goes the way the fingers go. A playing track only bends, as the jog wheel of a
    /// club player does, so that this cannot stop the music.
    fn move_track(&mut self, id: DeckId, index: usize, right: Pixels, cx: &mut Context<Self>) {
        const BEND_PER_PIXEL: f64 = 0.000_25;

        let deck = self.snapshot.deck(id);
        let pulling = self.rides[index].pulling;
        if !pulling && deck.playing && !deck.listening {
            let seconds = -f64::from(right) * BEND_PER_PIXEL;
            self.send_deck(id, DeckCommand::Bend(seconds), cx);
            return;
        }
        if !pulling {
            self.rides[index].pulling = true;
            self.send_deck(id, DeckCommand::Grab, cx);
        }
        let seconds = -f64::from(right) * self.seconds_per_pixel(id);
        self.send_deck(id, DeckCommand::Drag(seconds), cx);
    }

    /// Lets go of a pulled track, which then plays on if it was playing.
    fn stop_pulling(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Control::Deck(id, _) = self.rides[index].control
            && std::mem::take(&mut self.rides[index].pulling)
        {
            self.send_deck(id, DeckCommand::Release, cx);
        }
    }

    fn end_ride(&mut self, control: Control, cx: &mut Context<Self>) {
        if let Some(index) = self.rides.iter().position(|ride| ride.control == control) {
            self.stop_pulling(index, cx);
            self.rides.remove(index);
            cx.notify();
        }
    }

    /// Puts a control under the trackpad.
    fn ride(&mut self, control: Control, cx: &mut Context<Self>) {
        self.end_ride(control, cx);
        self.rides.push(Ride {
            control,
            fraction: None,
            pulling: false,
            moved: false,
            since: cx.background_executor().now(),
        });
        self.touch = self.touch.map(|_| Touch::default());
        cx.notify();
    }

    /// Whether this is the second of two quick taps.
    fn is_double_tap(&mut self, control: Control, cx: &mut Context<Self>) -> bool {
        const DOUBLE_TAP: Duration = Duration::from_millis(350);

        let now = cx.background_executor().now();
        let before = self.tapped.replace((control, now));
        before.is_some_and(|(tapped, at)| tapped == control && now - at < DOUBLE_TAP)
    }

    /// Ends a ride. Returns whether it was only a tap: short, and without moving anything.
    fn end_tap(&mut self, control: Control, cx: &mut Context<Self>) -> bool {
        const TAP: Duration = Duration::from_millis(500);

        let now = cx.background_executor().now();
        let ride = self.rides.iter().find(|ride| ride.control == control);
        let tapped = ride.is_some_and(|ride| !ride.moved && now - ride.since < TAP);
        self.end_ride(control, cx);
        tapped
    }

    /// Eases a slider back to where it rests.
    fn rest(&mut self, control: Control, cx: &mut Context<Self>) {
        if let Some(rest) = control.resting_fraction()
            && let Some(step) = control.ease(rest, Pace::Gentle)
        {
            self.send(
                match step {
                    Step::Deck(id, command) => Command::Deck(id, command),
                    Step::Crossfader(position, pace) => Command::EaseCrossfader(position, pace),
                    Step::Wait(_) => return,
                },
                cx,
            );
        }
    }

    fn move_selection(&mut self, rows: isize, cx: &mut Context<Self>) {
        let last = self.entries.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(rows).min(last);
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        if stroke.key == "escape" && self.menu.take().is_some() {
            cx.notify();
        }
        if stroke.modifiers.platform || stroke.modifiers.control || stroke.modifiers.alt {
            return;
        }
        let (key, shift) = keys::without_shift(&stroke.key, stroke.modifiers.shift);
        let Some(action) = keys::action_for(key, self.chord) else {
            return;
        };
        if event.is_held && !matches!(action, KeyAction::MoveSelection(_)) {
            return;
        }
        self.chord = keys::chord_of(key).or(self.chord);
        match action {
            KeyAction::Press(Control::Deck(id, DeckControl::Loop)) if shift => {
                self.send_deck(id, DeckCommand::Roll(Some(ROLL_BEATS)), cx);
            }
            KeyAction::Press(control) => self.press(control, cx),
            KeyAction::Ride(control) => {
                self.ride(control, cx);
                if self.is_double_tap(control, cx) {
                    self.rest(control, cx);
                }
            }
            KeyAction::PressOrRide(_, control) => self.ride(control, cx),
            KeyAction::Track(id) => self.ride(Control::Deck(id, DeckControl::Waveform), cx),
            KeyAction::Browse => self.browsing = Some(px(0.0)),
            KeyAction::Crossfade(position) => {
                self.slide(Control::Crossfader, position, cx);
                for ride in &mut self.rides {
                    if ride.control == Control::Crossfader {
                        ride.fraction = Some(position);
                    }
                }
            }
            KeyAction::MoveSelection(rows) => self.move_selection(rows, cx),
        }
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let (key, shift) = keys::without_shift(&stroke.key, stroke.modifiers.shift);
        if self.chord == Some(key) {
            self.chord = None;
            cx.notify();
        }
        // Whatever the key did as it went down, only these need ending.
        match keys::action_for(key, None) {
            Some(KeyAction::Press(control)) => self.lift(control, cx),
            Some(KeyAction::Ride(control)) => self.end_ride(control, cx),
            Some(KeyAction::PressOrRide(pressed, ridden)) => {
                match (self.end_tap(ridden, cx), shift) {
                    (true, true) => self.rest(ridden, cx),
                    (true, false) => self.press(pressed, cx),
                    (false, _) => {}
                }
            }
            Some(KeyAction::Track(id)) => {
                if self.end_tap(Control::Deck(id, DeckControl::Waveform), cx) {
                    let beats = if shift { -JUMP_BEATS } else { JUMP_BEATS };
                    self.send_deck(id, DeckCommand::JumpBeats(beats), cx);
                }
            }
            Some(KeyAction::Browse) => self.browsing = None,
            _ => {}
        }
    }
}

impl Render for DjView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.snapshot = self.remote.snapshot();
        self.notice_scrolling();
        self.advance_performance(cx);
        self.bounds.borrow_mut().clear();
        self.window_size = window.viewport_size();
        let panels = self.panels();
        let moving = self
            .snapshot
            .decks
            .iter()
            .any(|deck| deck.playing || deck.held || deck.peak > SILENT);
        if moving || self.performance.is_some() || self.snapshot.easing || !self.remote.is_settled()
        {
            window.request_animation_frame();
        }

        let strips = (panels.strip > 0.0).then(|| {
            let strips = DeckId::ALL.map(|id| self.waveform_strip(id, cx));
            let column = div().flex_none().flex().flex_col();
            column.gap(px(BETWEEN_STRIPS)).children(strips)
        });
        let mixer = (panels.mixer > 0.0).then(|| self.mixer_panel(cx));
        // Hears the trackpad before whatever is under the pointer does.
        let view = cx.entity();
        let trackpad = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
                    if phase.capture() && view.update(cx, |view, cx| view.swiped(event, cx)) {
                        cx.stop_propagation();
                    }
                });
            },
        );
        let pulling = matches!(self.grip, Some(Grip::Waveform { .. }));
        div()
            .id("dj")
            .track_focus(&self.focus)
            .on_action(cx.listener(|view, _: &OpenFolder, _, cx| view.choose_folder(cx)))
            .on_action(cx.listener(|view, _: &OpenMix, _, cx| view.choose_mix(cx)))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_mouse_move(cx.listener(Self::mouse_moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_released))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_released))
            .when(pulling, |root| root.cursor_grabbing())
            .size_full()
            .flex()
            .flex_col()
            .p(px(GAP))
            .bg(theme::background())
            .text_color(theme::text())
            .text_size(px(14.0))
            .font_family(theme::TEXT_FONT)
            .child(trackpad.absolute().size_0())
            .children(strips)
            .child(self.edge(Edge::Waveforms, cx))
            .child(
                div()
                    .flex_none()
                    .h(px(panels.decks))
                    .flex()
                    .child(self.deck_panel(DeckId::A, cx))
                    .child(self.edge(Edge::MixerLeft, cx))
                    .children(mixer)
                    .child(self.edge(Edge::MixerRight, cx))
                    .child(self.deck_panel(DeckId::B, cx)),
            )
            .child(self.edge(Edge::Decks, cx))
            .map(|root| match self.is_showing_mix() {
                true => root.child(self.mix_panel(cx)),
                false => root.child(self.browser_panel(cx)),
            })
    }
}

/// Saves what reading a track taught us, for next time.
fn record(library: &Mutex<Library>, read: &Analyzed) -> anyhow::Result<(TrackId, Summary)> {
    let track = &read.track;
    let summary = Summary {
        seconds: track.len() / track.sample_rate,
        bpm: track.grid.as_ref().map(|grid| grid.bpm(track.sample_rate)),
    };
    lock(library).record(track.id, summary)?;
    Ok((track.id, summary))
}

fn lock(library: &Mutex<Library>) -> MutexGuard<'_, Library> {
    library.lock().unwrap_or_else(PoisonError::into_inner)
}
