use crate::{
    Bus, Control, DeckControl,
    actions::{OpenFolder, OpenMix, OpenSettings, PlayOrPause, ShowMixes, ShowMusic},
    browser::ROW,
    deck::cue_label,
    dragging::Cargo,
    keys::{self, KeyAction},
    layout::{Edge, Layout, Panels, Settling},
    mixes::Mixes,
    motion::{Glide, Glow, Motion, Peak},
    outputs::Outputs,
    performance::Performance,
    scroll::Scroll,
    settings_store::SettingsStore,
    state::State,
    tabs::{Tab, Tabs},
    theme::{self, HAIRLINE},
    waveform,
    widgets::HANDLE,
};
use analysis::Analyzed;
use desktop::{Desktop, NowPlaying};
use engine::{Command, DeckCommand, DeckId, Pace, Snapshot, TrackId, range};
use gpui::{
    Action, App, Bounds, Context, FocusHandle, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollEvent, SharedString, Size,
    Subscription, Task, TouchPhase, Window, canvas, div, point, prelude::*, px,
};
use host::{Audio, Remote};
use library::{Entry, Library};
use settings::Settings;
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const JUMP_BEATS: f64 = 4.0;
const LOOP_BEATS: f64 = 4.0;
const ROLL_BEATS: f64 = 0.5;
const SILENT: f32 = 1e-3;
const STATUS_SECONDS: u64 = 8;

/// What the interface stands on.
pub struct Parts {
    pub remote: Remote,
    pub audio: Arc<dyn Audio>,
    pub desktop: Arc<dyn Desktop>,
    pub library: Library,
    pub state_path: PathBuf,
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
    Scrollbar {
        /// From the start of its thumb to the pointer.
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
    /// How far they have gone towards the next length, for a loop.
    toward: f32,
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
    pub(crate) library: Arc<Mutex<Library>>,
    pub(crate) entries: Vec<Entry>,
    pub(crate) selected: usize,
    /// How many tracks are still to be read.
    pub(crate) unread: usize,
    /// How to draw every track read for a deck so far, without its sound, which is nearly all of its
    /// size and only for the engine.
    pub(crate) drawn: HashMap<TrackId, Analyzed>,
    pub(crate) loading: [Option<Task<()>>; 2],
    /// Replacing these cancels whatever the library was still working through.
    pub(crate) library_jobs: Vec<Task<()>>,
    /// Adding files from outside to it.
    pub(crate) adding: Task<()>,
    /// Looking for what is in a folder, so `entries` are out of date.
    pub(crate) is_scanning: bool,
    /// The settings last followed. `None` until there are some that can be read.
    pub(crate) settings: Option<Settings>,
    pub(crate) mixes: Mixes,
    pub(crate) tabs: Tabs,
    /// The mix being performed.
    pub(crate) performance: Option<Performance>,
    pub(crate) outputs: Outputs,
    pub(crate) desktop: Arc<dyn Desktop>,
    /// What it was last told is playing.
    pub(crate) told: Option<NowPlaying>,
    pub(crate) telling: Task<()>,
    media_keys: Task<()>,
    state_path: PathBuf,
    saving: Task<()>,
    pub(crate) layout: Layout,
    /// Where it was last put, to be there next time.
    headphone_volume: f32,
    pub(crate) settling: Option<Settling>,
    /// The panels as last drawn.
    pub(crate) shown: Panels,
    pub(crate) motion: Motion,
    /// The track last drawn on each deck, and how far its waveform has come into sight.
    pub(crate) arrivals: [(Option<TrackId>, Glide); 2],
    peaks: [Peak; 2],
    /// The loudest each deck has been lately.
    pub(crate) marks: [f32; 2],
    /// How many beats each deck's next loop goes round.
    loops: [f64; 2],
    /// Each deck's roll, while its key is down.
    rolls: [Option<f64>; 2],
    /// The title bar is held, and moving would take the window along.
    pub(crate) is_moving_window: bool,
    /// As last drawn.
    pub(crate) window_size: Size<Pixels>,
    pub(crate) menu: Option<Bus>,
    pub(crate) hovered: Option<Control>,
    /// The row of a list under the pointer.
    pub(crate) pointed_row: Option<Control>,
    /// What is being dragged over the window.
    pub(crate) cargo: Option<Cargo>,
    pub(crate) grip: Option<Grip>,
    pub(crate) rides: Vec<Ride>,
    /// The key being held that changes what others do.
    pub(crate) chord: Option<&'static str>,
    /// How far fingers have gone towards the next library row, while they move the selection.
    browsing: Option<Pixels>,
    /// The sliders whose keys have just gone down, and when, until fingers move them.
    tapped: Vec<(Control, Instant)>,
    /// `None` once the fingers leave, though the trackpad goes on reporting movement.
    touch: Option<Touch>,
    /// How far along the overview under the pointer it is.
    pub(crate) pointed: f32,
    pub(crate) bounds: Rc<RefCell<HashMap<Control, Bounds<Pixels>>>>,
    pub(crate) status: Option<SharedString>,
    status_timer: Task<()>,
    pub(crate) scroll: Scroll,
    focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

/// What is on screen, for drawing it and for `dj`.
impl DjView {
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Every control on screen that can be used.
    pub fn controls(&self) -> Vec<Control> {
        let bounds = self.bounds.borrow();
        let open = bounds.keys().filter(|control| !self.is_closed(**control));
        open.copied().collect()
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
            Control::Follow => Some("Back to Now".into()),
            Control::PlayAll => Some(self.play_or_pause_label()),
            Control::Tab(tab) => Some(self.tab_label(tab)),
            Control::Mix(index) => {
                let mix = self.mixes.files.get(index);
                mix.map(|mix| mix.name.clone().into())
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

    /// Of the row that is selected in the list that keys act on.
    pub(crate) fn selected_name(&self) -> Option<SharedString> {
        match self.tab() {
            Tab::Mixes => self.mixes.selected().map(|mix| mix.name.clone().into()),
            Tab::Music | Tab::Performance => {
                self.selected().map(|entry| entry.title.clone().into())
            }
        }
    }

    /// The line at the top: a problem, or else how much is in the list.
    pub fn message(&self) -> SharedString {
        if let Some(status) = &self.status {
            return status.clone();
        }
        if self.tab() == Tab::Mixes {
            return self.mixes.count();
        }
        match (self.unread, self.entries.len()) {
            (0, 0) => "".into(),
            (0, 1) => "1 track".into(),
            (0, count) => format!("{count} tracks").into(),
            (unread, _) => format!("Reading {unread} more…").into(),
        }
    }

    /// What went wrong lately.
    pub fn problem(&self) -> Option<SharedString> {
        self.status.clone()
    }

    /// Whether each deck shows the waveform of the track that is on it.
    pub fn shows_every_track(&self) -> bool {
        DeckId::ALL
            .into_iter()
            .all(|id| self.snapshot.deck(id).track.is_none() || self.drawn(id).is_some())
    }

    /// Whether a control is out of sight because its panel is closed.
    pub fn is_closed(&self, control: Control) -> bool {
        let panels = self.panels();
        let is_list_closed = panels.library == 0.0;
        match control {
            // What is opening is not there to be used yet.
            _ if self.is_settling() => true,
            Control::StopMix => self.page().is_none(),
            Control::Tab(tab) => {
                is_list_closed || (tab == Tab::Performance && self.page().is_none())
            }
            Control::Follow => is_list_closed || !self.is_looking_elsewhere(),
            Control::Scrollbar => !self.has_scrollbar(),
            Control::Line(_) => is_list_closed || self.tab() != Tab::Performance,
            Control::Mix(_) | Control::PlayMix | Control::EditMix => {
                is_list_closed || self.tab() != Tab::Mixes || self.mixes.files.is_empty()
            }
            Control::Row(_) | Control::Deck(_, DeckControl::Load) => {
                is_list_closed || self.tab() != Tab::Music
            }
            Control::Deck(_, DeckControl::Waveform) => panels.strip == 0.0,
            Control::HeadphoneVolume => {
                self.menu != Some(Bus::Headphones) || !self.outputs.has_headphones()
            }
            Control::Crossfader
            | Control::HeadphoneMix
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

    /// How many beats a deck goes round, or would.
    pub fn loop_beats(&self, id: DeckId) -> f64 {
        let looping = self.snapshot.deck(id).looping;
        looping.map_or(self.loops[id as usize], |looping| looping.beats)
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
            desktop,
            library,
            state_path,
        } = parts;
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let entries = library.entries();
        let state = State::load(&state_path);
        let motion = Motion::new(cx);
        let window_size = window.viewport_size();
        let mut view = Self {
            snapshot: remote.snapshot(),
            remote,
            library: Arc::new(Mutex::new(library)),
            entries: Vec::new(),
            selected: 0,
            unread: 0,
            drawn: HashMap::new(),
            loading: [None, None],
            library_jobs: Vec::new(),
            adding: Task::ready(()),
            is_scanning: false,
            settings: None,
            mixes: Mixes::new(),
            tabs: Tabs::default(),
            performance: None,
            outputs: Outputs::new(audio, state.outputs),
            desktop,
            told: None,
            telling: Task::ready(()),
            media_keys: Task::ready(()),
            state_path,
            saving: Task::ready(()),
            layout: state.layout,
            headphone_volume: state.headphone_volume,
            settling: None,
            shown: state.layout.fit(window_size),
            arrivals: [(None, Glide::at(1.0)); 2],
            peaks: [Peak::new(&motion); 2],
            marks: [0.0; 2],
            motion,
            loops: [LOOP_BEATS; 2],
            rolls: [None; 2],
            is_moving_window: false,
            window_size,
            menu: None,
            hovered: None,
            pointed_row: None,
            cargo: None,
            grip: None,
            rides: Vec::new(),
            chord: None,
            browsing: None,
            tapped: Vec::new(),
            touch: None,
            pointed: 0.0,
            bounds: Rc::default(),
            status: None,
            status_timer: Task::ready(()),
            scroll: Scroll::new(ROW),
            focus,
            _subscriptions: [
                cx.observe_global::<SettingsStore>(Self::follow_settings),
                cx.observe_window_activation(window, |view, window, cx| {
                    if window.is_window_active() {
                        // It is in another app that they are edited, and mixes too.
                        if view.tab() == Tab::Mixes {
                            view.find_mixes(cx);
                        }
                        return SettingsStore::reload(cx);
                    }
                    // The system does not report keys or buttons released while another window has focus.
                    view.let_go(cx);
                    view.chord = None;
                    view.browsing = None;
                    while let Some(ride) = view.rides.last() {
                        view.end_ride(ride.control, cx);
                    }
                    for id in DeckId::ALL {
                        view.lift(Control::Deck(id, DeckControl::Cue), cx);
                        view.lift(Control::Deck(id, DeckControl::Loop), cx);
                    }
                }),
            ],
        };
        match entries {
            Ok(entries) => view.entries = entries,
            Err(error) => view.report(error, cx),
        }
        view.slide(Control::HeadphoneVolume, state.headphone_volume, cx);
        view.watch_outputs(cx);
        view.follow_settings(cx);
        view.media_keys = view.hear_media_keys(cx);
        Self::obey(cx, |view, _: &OpenSettings, cx| view.edit_settings(cx));
        Self::obey(cx, |view, _: &OpenFolder, cx| view.choose_folder(cx));
        Self::obey(cx, |view, _: &OpenMix, cx| view.choose_mix(cx));
        Self::obey(cx, |view, _: &PlayOrPause, cx| view.play_or_pause(cx));
        Self::obey(cx, |view, _: &ShowMusic, cx| view.show_tab(Tab::Music, cx));
        Self::obey(cx, |view, _: &ShowMixes, cx| view.show_tab(Tab::Mixes, cx));
        view
    }

    /// Does what an action asks for, even while the window is minimized.
    fn obey<A: Action>(cx: &mut Context<Self>, act: fn(&mut Self, &A, &mut Context<Self>)) {
        let view = cx.weak_entity();
        App::on_action(cx, move |action: &A, cx| {
            view.update(cx, |view, cx| act(view, action, cx)).ok();
        });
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
    pub(crate) fn save_state(&mut self, cx: &mut Context<Self>) {
        let state = State {
            outputs: self.outputs.wanted().clone(),
            layout: self.layout,
            headphone_volume: self.headphone_volume,
        };
        let path = self.state_path.clone();
        let before = std::mem::replace(&mut self.saving, Task::ready(()));
        self.saving = cx.background_spawn(async move {
            before.await;
            state.save(&path).ok();
        });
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
        self.motion.flash(control, Glow::Pressed);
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
                let beats = (!looping).then_some(self.loops[id as usize]);
                self.send_deck(id, DeckCommand::Loop(beats), cx);
            }
            Control::Deck(id, DeckControl::LoopHalve) => self.resize_loop(id, 0.5, cx),
            Control::Deck(id, DeckControl::LoopDouble) => self.resize_loop(id, 2.0, cx),
            Control::Line(number) => {
                self.look_back(cx);
                self.go_to_line(number, cx);
            }
            Control::Row(index) => {
                self.selected = index;
                cx.notify();
            }
            Control::Mix(index) => {
                self.mixes.selected = index;
                cx.notify();
            }
            Control::PlayMix => self.play_selected_mix(cx),
            Control::EditMix => self.edit_selected_mix(cx),
            Control::Tab(tab) => self.choose_tab(tab, cx),
            _ => {}
        }
    }

    /// Ends a press, by mouse or key.
    fn lift(&mut self, control: Control, cx: &mut Context<Self>) {
        match control {
            Control::Deck(id, DeckControl::Cue) => self.send_deck(id, DeckCommand::ReleaseCue, cx),
            Control::Deck(id, DeckControl::Loop) => {
                self.rolls[id as usize] = None;
                self.send_deck(id, DeckCommand::Roll(None), cx);
            }
            _ => {}
        }
    }

    fn roll(&mut self, id: DeckId, beats: f64, cx: &mut Context<Self>) {
        self.rolls[id as usize] = Some(beats);
        self.send_deck(id, DeckCommand::Roll(Some(beats)), cx);
    }

    /// Makes what a deck goes round so many times as long, from where it starts, or if it is not going
    /// round anything, what it will. A roll's length is not kept.
    fn resize_loop(&mut self, id: DeckId, times: f64, cx: &mut Context<Self>) {
        let resized = |beats: f64| (beats * times).clamp(*range::LOOP.start(), *range::LOOP.end());
        if let Some(beats) = self.rolls[id as usize] {
            return self.roll(id, resized(beats), cx);
        }
        let beats = resized(self.loop_beats(id));
        self.loops[id as usize] = beats;
        if let Some(looping) = &mut self.snapshot.decks[id as usize].looping {
            // It may change again before the engine says that it has.
            looping.beats = beats;
            self.send_deck(id, DeckCommand::Loop(Some(beats)), cx);
        }
        cx.notify();
    }

    pub(crate) fn slide(&mut self, control: Control, fraction: f32, cx: &mut Context<Self>) {
        if let Control::Deck(id, DeckControl::Overview) = control {
            let place = f64::from(fraction.clamp(0.0, 1.0)) * self.snapshot.deck(id).duration;
            self.send_deck(id, DeckCommand::SeekSeconds(place), cx);
        } else {
            self.slide_at(control, fraction, Pace::AT_ONCE, cx);
        }
    }

    fn slide_at(&mut self, control: Control, fraction: f32, pace: Pace, cx: &mut Context<Self>) {
        if control == Control::HeadphoneVolume {
            self.headphone_volume = fraction.clamp(0.0, 1.0);
        }
        if let Some(command) = control.slide(fraction, pace) {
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
        // A menu can still be seen as it closes.
        if self.is_closed(control) {
            return;
        }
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
        waveform::visible_seconds(self.snapshot.deck(id)) / f64::from(self.window_size.width)
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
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
            Some(Grip::Scrollbar { offset }) => self.drag_scrollbar(offset, event.position, cx),
            Some(Grip::Button(_)) | None => {}
        }
    }

    fn mouse_released(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.is_moving_window = false;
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
            Some(
                Grip::Edge { .. }
                | Grip::Slider {
                    control: Control::HeadphoneVolume,
                    ..
                },
            ) => self.save_state(cx),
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
        /// How many times a loop doubles in that far.
        const LENGTHS: f32 = 8.0;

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
                // Its buttons are side by side, and more is up everywhere else.
                Control::Deck(_, DeckControl::Loop) => right + up,
                Control::Deck(DeckId::A, _) if trading => -right,
                _ if trading => right,
                _ => up,
            };
            if distance == 0.0 {
                continue;
            }
            self.tapped.retain(|(tapped, _)| *tapped != control);
            self.rides[index].moved = true;
            if let Control::Deck(id, DeckControl::Waveform) = control {
                self.move_track(id, index, moved.x, cx);
                continue;
            }
            if let Control::Deck(id, DeckControl::Loop) = control {
                let toward = self.rides[index].toward + distance * LENGTHS;
                self.rides[index].toward = toward.fract();
                self.resize_loop(id, 2.0f64.powf(toward.trunc().into()), cx);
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
            toward: 0.0,
            moved: false,
            since: cx.background_executor().now(),
        });
        self.touch = self.touch.map(|_| Touch::default());
        cx.notify();
    }

    /// Whether this is the second of two quick taps, whatever else is tapped between them.
    fn is_double_tap(&mut self, control: Control, cx: &mut Context<Self>) -> bool {
        const DOUBLE_TAP: Duration = Duration::from_millis(350);

        let now = cx.background_executor().now();
        self.tapped.retain(|(_, at)| now - *at < DOUBLE_TAP);
        let is_second = self.tapped.iter().any(|(tapped, _)| *tapped == control);
        self.tapped.push((control, now));
        is_second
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
    pub(crate) fn rest(&mut self, control: Control, cx: &mut Context<Self>) {
        if let Some(rest) = control.resting_fraction() {
            self.slide_at(control, rest, Pace::Gentle, cx);
            if control == Control::HeadphoneVolume {
                self.save_state(cx);
            }
        }
    }

    fn move_selection(&mut self, rows: isize, cx: &mut Context<Self>) {
        let (selected, count, scroll) = match self.tab() {
            Tab::Mixes => (
                &mut self.mixes.selected,
                self.mixes.files.len(),
                &mut self.mixes.scroll,
            ),
            Tab::Music | Tab::Performance => {
                (&mut self.selected, self.entries.len(), &mut self.scroll)
            }
        };
        let last = count.saturating_sub(1);
        *selected = selected.saturating_add_signed(rows).min(last);
        scroll.reveal(*selected);
        cx.notify();
    }

    pub(crate) fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index;
        self.scroll.reveal(index);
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
            // It acts at once, and while it is down fingers make it longer or shorter.
            KeyAction::Press(control @ Control::Deck(id, DeckControl::Loop)) => {
                match shift {
                    true => self.roll(id, ROLL_BEATS, cx),
                    false => self.press(control, cx),
                }
                self.ride(control, cx);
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
            Some(KeyAction::Press(control)) => {
                self.end_ride(control, cx);
                self.lift(control, cx);
            }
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
        self.advance_performance(cx);
        let mut drawn = self.bounds.borrow_mut();
        // Nothing says that the pointer has left what is no longer there.
        self.hovered = self.hovered.filter(|control| drawn.contains_key(control));
        self.pointed_row = self.pointed_row.filter(|row| drawn.contains_key(row));
        drawn.clear();
        drop(drawn);
        self.window_size = window.viewport_size();
        self.cargo = self.cargo.filter(|_| cx.has_active_drag());
        self.tell_desktop();
        self.motion.begin(cx);
        self.shown = self.settle_panels();
        let panels = self.shown;
        for id in DeckId::ALL {
            let deck = self.snapshot.deck(id);
            self.marks[id as usize] = self.peaks[id as usize].hear(deck.peak, &self.motion);
            let (track, clear) = &mut self.arrivals[id as usize];
            if *track != deck.track {
                *track = deck.track;
                *clear = Glide::at(0.0);
                clear.go(1.0, &self.motion);
            }
        }
        let has_moved = match self.tab() {
            Tab::Performance => self.follow_mix(panels.library),
            Tab::Mixes => {
                let rows = self.mixes.files.len();
                let scroll = &mut self.mixes.scroll;
                scroll.advance(rows, panels.library, &self.motion)
            }
            Tab::Music => {
                let rows = self.entries.len();
                self.scroll.advance(rows, panels.library, &self.motion)
            }
        };
        let moving = self
            .snapshot
            .decks
            .iter()
            .any(|deck| deck.playing || deck.held || deck.peak > SILENT);
        if moving
            || self.is_performance_moving()
            || self.snapshot.easing
            || !self.remote.is_settled()
        {
            window.request_animation_frame();
        }

        let strips = (panels.strip > 0.0).then(|| {
            let strips = DeckId::ALL.map(|id| self.waveform_strip(id, cx));
            let line = || div().h(px(HAIRLINE)).bg(theme::hairline());
            let [a, b] = strips;
            let column = div().flex_none().flex().flex_col().bg(theme::well());
            column.child(a).child(line()).child(b).child(line())
        });
        let line = || div().flex_none().w(px(HAIRLINE)).bg(theme::hairline());
        let mixer = (panels.mixer > 0.0).then(|| {
            let mixer = div().flex_none().w(px(panels.mixer)).h_full();
            let mixer = mixer.overflow_hidden().flex().justify_center();
            mixer.child(self.mixer_panel(cx))
        });
        let list = (panels.library > 0.0).then(|| {
            let list = match self.tab() {
                Tab::Performance => self.mix_panel(has_moved, cx).into_any_element(),
                Tab::Mixes => self.mixes_panel(has_moved, cx).into_any_element(),
                Tab::Music => self.browser_panel(has_moved, cx).into_any_element(),
            };
            let list = div()
                .id("list")
                .flex_1()
                .min_w_0()
                .h_full()
                .on_scroll(cx.listener(|view, _, _, cx| view.scrolled_by_hand(cx)))
                .child(list);
            div()
                .flex_none()
                .h(px(panels.library + HAIRLINE))
                .border_t(px(HAIRLINE))
                .border_color(theme::hairline())
                .overflow_hidden()
                .flex()
                .child(self.sidebar(cx))
                .child(list)
        });
        // Hears the trackpad before whatever is under the pointer does, and follows the pointer over
        // anything while it holds something.
        let view = cx.entity();
        let hands = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event({
                    let view = view.clone();
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase.bubble() {
                            view.update(cx, |view, cx| view.mouse_moved(event, cx));
                        }
                    }
                });
                window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
                    if phase.capture() && view.update(cx, |view, cx| view.swiped(event, cx)) {
                        cx.stop_propagation();
                    }
                });
            },
        );
        // Last, as rows are made while the lists they are in are laid out.
        let view = cx.entity();
        let keep_moving = canvas(
            move |_, window, cx| {
                if view.read(cx).motion.is_moving() {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        );
        let pulling = matches!(self.grip, Some(Grip::Waveform { .. }));
        div()
            .id("dj")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_released))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_released))
            .when(pulling, |root| root.cursor_grabbing())
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .bg(theme::pane())
            .text_color(theme::text())
            .text_size(theme::BODY)
            .font_family(theme::TEXT_FONT)
            .map(|root| self.take_drops(root, cx))
            .child(hands.absolute().size_0())
            .child(self.title_bar(window, cx))
            .children(strips)
            .child(
                div()
                    .flex_none()
                    .h(px(panels.decks))
                    .flex()
                    .child(self.deck_panel(DeckId::A, cx))
                    .child(line())
                    .children(mixer)
                    .child(line())
                    .child(self.deck_panel(DeckId::B, cx)),
            )
            .children(list)
            .children(Edge::ALL.map(|edge| self.edge(edge, cx)))
            .children(self.mix_drop_target(&panels, cx))
            .child(keep_moving.absolute().size_0())
    }
}
