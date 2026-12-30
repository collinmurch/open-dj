use crate::{
    Bus, Control, DeckControl,
    actions::{
        EditFile, EjectMix, LoadTrack, OpenFolder, OpenMix, OpenSettings, PlayMix, PlayOrPause,
        RevealFile, ShowMixes, ShowMusic,
    },
    deck::{Look, cue_label},
    hands::Hands,
    layout::{Edge, Pane},
    loops::Loops,
    mixes::Mixes,
    motion::{Glow, Motion},
    notifications::Notifications,
    outputs::Outputs,
    panes::Arrangement,
    performance::Performance,
    playback::System,
    pointer::{Grip, Pointer},
    popup::Popup,
    reading::{Catalog, Music},
    settings_store::SettingsStore,
    state::{Memory, State},
    status::Status,
    tabs::{Tab, Tabs},
    theme,
};
use desktop::Desktop;
use engine::{Command, DeckCommand, DeckId, Snapshot};
use gpui::{
    Action, App, Bounds, Context, FocusHandle, MouseButton, MouseMoveEvent, Pixels, Render,
    ScrollEvent, SharedString, Subscription, Window, canvas, div, prelude::*,
};
use host::{Audio, Remote};
use library::{Entry, Library};
use settings::Settings;
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc, sync::Arc};

const SILENT: f32 = 1e-3;

pub struct Parts {
    pub remote: Remote,
    pub audio: Arc<dyn Audio>,
    pub desktop: Arc<dyn Desktop>,
    pub library: Library,
    /// Where `~` is.
    pub home: PathBuf,
    pub state_path: PathBuf,
}

/// The whole window. Mixing state lives only in the engine: this sends commands and draws the
/// latest `Snapshot`.
pub struct DjView {
    pub(crate) remote: Remote,
    pub(crate) snapshot: Snapshot,
    pub(crate) music: Music,
    pub(crate) mixes: Mixes,
    /// The settings last applied. `None` until some can be read.
    pub(crate) settings: Option<Settings>,
    pub(crate) tabs: Tabs,
    pub(crate) performance: Option<Performance>,
    pub(crate) outputs: Outputs,
    pub(crate) system: System,
    pub(crate) memory: Memory,
    pub(crate) arrangement: Arrangement,
    pub(crate) motion: Motion,
    pub(crate) looks: [Look; 2],
    pub(crate) loops: Loops,
    pub(crate) pointer: Pointer,
    pub(crate) popup: Popup,
    pub(crate) notifications: Notifications,
    pub(crate) hands: Hands,
    pub(crate) status: Status,
    pub(crate) bounds: Rc<RefCell<HashMap<Control, Bounds<Pixels>>>>,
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

    /// The label of a control whose label changes.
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
            Control::MenuItem(index) => self.menu_label(index),
            Control::Follow | Control::LoadChanges | Control::ResetMix => {
                Some(control.title().into())
            }
            Control::PlayAll => Some(self.play_or_pause_label()),
            Control::Tab(tab) => Some(self.tab_label(tab)),
            Control::Mix(index) => self.mixes.list.name(index),
            Control::Line(number) => self.time_beside(number.checked_sub(1)?),
            Control::Row(index) => self.music.list.name(index),
            _ => None,
        }
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.music.list.selected()
    }

    pub(crate) fn selected_name(&self) -> Option<SharedString> {
        match self.tab() {
            Tab::Mixes => self.mixes.list.selected_name(),
            Tab::Music | Tab::Performance => self.music.list.selected_name(),
        }
    }

    pub fn tracks(&self) -> usize {
        self.music.list.items.len()
    }

    /// Whether each deck shows its track's waveform.
    pub fn shows_every_track(&self) -> bool {
        DeckId::ALL
            .into_iter()
            .all(|id| self.snapshot.deck(id).track.is_none() || self.drawn(id).is_some())
    }

    /// Whether a control is hidden because its pane is closed.
    pub fn is_closed(&self, control: Control) -> bool {
        let is_closed = |pane| !self.arrangement.is_open(pane);
        let is_list_closed = is_closed(Pane::Library);
        match control {
            // Nothing can be used while a pane is opening.
            _ if self.arrangement.is_settling() => true,
            Control::EjectMix => self.page().is_none(),
            Control::EjectTab => {
                let tab = Control::Tab(Tab::Performance);
                self.pointer.row() != Some(tab) || self.is_closed(tab)
            }
            Control::Tab(tab) => is_list_closed || is_closed(Pane::Sidebar) || !self.has_tab(tab),
            // It is at the side of the list.
            Control::Edge(Edge::Sidebar) => is_list_closed,
            Control::Follow => is_list_closed || !self.is_looking_elsewhere(),
            Control::LoadChanges | Control::ResetMix => !self.is_offered(control),
            Control::Scrollbar => !self.has_scrollbar(),
            Control::Line(_) => is_list_closed || self.tab() != Tab::Performance,
            Control::Mix(_) | Control::PlayMix | Control::EditMix => {
                is_list_closed || self.tab() != Tab::Mixes || self.mixes.list.items.is_empty()
            }
            Control::Row(_) | Control::Deck(_, DeckControl::Load) => {
                is_list_closed || self.tab() != Tab::Music
            }
            Control::Deck(_, DeckControl::Waveform) => is_closed(Pane::Waveforms),
            Control::HeadphoneVolume => {
                let menu = Control::Output(Bus::Headphones);
                self.popup.of() != Some(menu) || !self.outputs.has_headphones()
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
            ) => is_closed(Pane::Mixer),
            _ => false,
        }
    }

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
            home,
            state_path,
        } = parts;
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let entries = library.entries().map(Catalog::new);
        let state = State::load(&state_path);
        let motion = Motion::new(cx);
        let mut view = Self {
            snapshot: remote.snapshot(),
            remote,
            music: Music::new(library, home),
            mixes: Mixes::new(),
            settings: None,
            tabs: Tabs::default(),
            performance: None,
            outputs: Outputs::new(audio, state.outputs),
            system: System::new(desktop),
            memory: Memory::new(state_path, state.headphone_volume),
            arrangement: Arrangement::new(state.panes, window.viewport_size()),
            looks: DeckId::ALL.map(|_| Look::new(&motion)),
            motion,
            loops: Loops::default(),
            pointer: Pointer::default(),
            popup: Popup::default(),
            notifications: Notifications::default(),
            hands: Hands::default(),
            status: Status::new(),
            bounds: Rc::default(),
            focus,
            _subscriptions: [
                cx.observe_global::<SettingsStore>(Self::follow_settings),
                cx.observe_window_activation(window, |view, window, cx| {
                    if window.is_window_active() {
                        // Settings and mixes are edited in another app.
                        if view.tab() == Tab::Mixes {
                            view.find_mixes(cx);
                        }
                        return SettingsStore::reload(cx);
                    }
                    view.take_hands_off(cx);
                }),
            ],
        };
        match entries {
            Ok(entries) => view.music.replace(entries),
            Err(error) => view.report(error, cx),
        }
        view.slide(Control::HeadphoneVolume, state.headphone_volume, cx);
        view.watch_outputs(cx);
        view.follow_settings(cx);
        view.hear_media_keys(cx);
        Self::obey(cx, |view, _: &OpenSettings, cx| view.edit_settings(cx));
        Self::obey(cx, |view, _: &OpenFolder, cx| view.choose_folder(cx));
        Self::obey(cx, |view, _: &OpenMix, cx| view.choose_mix(cx));
        Self::obey(cx, |view, EditFile(file), cx| view.edit(file.clone(), cx));
        Self::obey(cx, |view, RevealFile(file), cx| {
            view.reveal(file.clone(), cx)
        });
        Self::obey(cx, |view, PlayMix(file), cx| {
            view.play_mix(file.clone(), cx)
        });
        Self::obey(cx, |view, LoadTrack(deck, entry), cx| {
            view.load(*deck, entry.clone(), cx)
        });
        Self::obey(cx, |view, _: &EjectMix, cx| view.eject_mix(cx));
        Self::obey(cx, Self::play_through);
        Self::obey(cx, |view, _: &PlayOrPause, cx| view.play_or_pause(cx));
        Self::obey(cx, |view, _: &ShowMusic, cx| view.show_tab(Tab::Music, cx));
        Self::obey(cx, |view, _: &ShowMixes, cx| view.show_tab(Tab::Mixes, cx));
        view
    }

    fn obey<A: Action>(cx: &mut Context<Self>, act: fn(&mut Self, &A, &mut Context<Self>)) {
        let view = cx.weak_entity();
        App::on_action(cx, move |action: &A, cx| {
            view.update(cx, |view, cx| act(view, action, cx)).ok();
        });
    }

    pub(crate) fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        match self.remote.send(command) {
            Ok(()) => cx.notify(),
            Err(error) => self.report(error, cx),
        }
    }

    pub(crate) fn send_deck(&mut self, id: DeckId, command: DeckCommand, cx: &mut Context<Self>) {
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
                    self.popup.open_under(Control::Output(Bus::Headphones));
                    self.report(
                        anyhow::anyhow!("Choose a headphone output to hear this deck in"),
                        cx,
                    );
                } else {
                    self.popup.close();
                }
                self.send_deck(id, DeckCommand::ToggleMonitor, cx);
            }
            Control::Deck(id, DeckControl::Loop) => self.toggle_loop(id, cx),
            Control::Deck(id, DeckControl::LoopHalve) => self.resize_loop(id, 0.5, cx),
            Control::Deck(id, DeckControl::LoopDouble) => self.resize_loop(id, 2.0, cx),
            Control::Line(number) => {
                self.look_back(cx);
                self.go_to_line(number, cx);
            }
            Control::Row(index) => {
                self.music.list.select(index);
                cx.notify();
            }
            Control::Mix(index) => {
                self.mixes.list.select(index);
                cx.notify();
            }
            Control::PlayMix => self.play_selected_mix(cx),
            Control::EditMix => self.edit_selected_mix(cx),
            Control::Tab(tab) => self.choose_tab(tab, cx),
            _ => {}
        }
    }

    /// Ends a press by mouse or key.
    pub(crate) fn lift(&mut self, control: Control, cx: &mut Context<Self>) {
        match control {
            Control::Deck(id, DeckControl::Cue) => self.send_deck(id, DeckCommand::ReleaseCue, cx),
            Control::Deck(id, DeckControl::Loop) => self.end_roll(id, cx),
            _ => {}
        }
    }

    /// Whether anything changes by itself between frames.
    fn is_moving(&mut self) -> bool {
        let mut decks = self.snapshot.decks.iter();
        decks.any(|deck| deck.playing || deck.held || deck.peak > SILENT)
            || self.is_performance_moving()
            || self.snapshot.easing
            || !self.remote.is_settled()
    }

    /// Gets trackpad events before whatever is under the pointer, and follows the pointer anywhere
    /// while it holds something.
    fn feel(cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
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
        )
        .absolute()
        .size_0()
    }
}

impl Render for DjView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.snapshot = self.remote.snapshot();
        self.advance_performance(cx);
        let mut drawn = self.bounds.borrow_mut();
        self.pointer
            .begin(|control| drawn.contains_key(&control), cx.has_active_drag());
        self.popup.begin(|control| drawn.contains_key(&control));
        drawn.clear();
        drop(drawn);
        self.tell_desktop();
        self.motion.begin(cx);
        self.arrangement.begin(window.viewport_size(), &self.motion);
        for (look, deck) in self.looks.iter_mut().zip(&self.snapshot.decks) {
            look.begin(deck, &self.motion);
        }
        let has_moved = self.advance_list(self.arrangement.size(Pane::Library));
        if self.is_moving() {
            window.request_animation_frame();
        }

        // Last, since rows are made while their lists are laid out.
        let view = cx.entity();
        let keep_moving = canvas(
            move |_, window, cx| {
                if view.read(cx).motion.is_moving() {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        );
        let pulling = matches!(self.pointer.grip(), Some(Grip::Waveform { .. }));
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
            .child(Self::feel(cx))
            .child(self.title_bar(window, cx))
            .child(self.board(cx))
            .child(self.library(has_moved, cx))
            .child(self.notification_stack(cx))
            .children(self.popups_at_pointer(cx))
            .child(keep_moving.absolute().size_0())
    }
}
