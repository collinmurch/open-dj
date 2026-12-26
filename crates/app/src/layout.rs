//! How the window is shared out between its panels.

use crate::{
    Control, DjView,
    motion::{Glide, Glow},
    tabs,
    theme::{self, HAIRLINE},
    view::Grip,
};
use gpui::{
    Context, CursorStyle, IntoElement, MouseButton, MouseDownEvent, Pixels, Point, Size, canvas,
    div, prelude::*, px,
};
use serde::{Deserialize, Serialize};

/// The height of the title bar.
pub const BAR: f32 = 40.0;

const LEAST_STRIP: f32 = 32.0;
const LEAST_DECK_HEIGHT: f32 = 180.0;
/// Any narrower, and the words on its buttons meet their keys.
const LEAST_DECK_WIDTH: f32 = 326.0;
pub const LEAST_MIXER: f32 = 498.0;
const LEAST_LIBRARY: f32 = tabs::LEAST_HEIGHT;
/// How near an edge must come to its original place to jump to it.
const SNAP: f32 = 10.0;

/// A boundary that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    /// Under the moving waveforms.
    Waveforms,
    /// Under the decks.
    Decks,
    /// Either side of the mixer. They move together, so the decks stay as wide as each other.
    MixerLeft,
    MixerRight,
}

impl Edge {
    pub const ALL: [Self; 4] = [
        Self::Waveforms,
        Self::Decks,
        Self::MixerLeft,
        Self::MixerRight,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Waveforms => "edge.waveforms",
            Self::Decks => "edge.decks",
            Self::MixerLeft => "edge.mixer_left",
            Self::MixerRight => "edge.mixer_right",
        }
    }

    fn is_upright(self) -> bool {
        matches!(self, Self::MixerLeft | Self::MixerRight)
    }

    fn cursor(self) -> CursorStyle {
        match self.is_upright() {
            true => CursorStyle::ResizeLeftRight,
            false => CursorStyle::ResizeUpDown,
        }
    }

    fn along(self, point: Point<Pixels>) -> f32 {
        f32::from(if self.is_upright() { point.x } else { point.y })
    }
}

/// The sizes the user asked for. A small window may not have room for them, but does not change
/// them, so they come back when it grows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// The height of each moving waveform, or 0 if they are closed.
    strip: f32,
    decks: f32,
    /// The mixer's width, or 0 if it is closed.
    mixer: f32,
    /// Closed, it leaves its room to the decks.
    library_open: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            strip: 110.0,
            decks: 270.0,
            mixer: 536.0,
            library_open: true,
        }
    }
}

/// The sizes that fit the window.
#[derive(Clone, Copy, Debug)]
pub struct Panels {
    pub strip: f32,
    pub decks: f32,
    pub mixer: f32,
    /// Whatever height is left, or 0 if it is closed.
    pub library: f32,
}

impl Panels {
    /// The height of the moving waveforms, with a line under each.
    fn strips(&self) -> f32 {
        match self.strip {
            0.0 => 0.0,
            strip => 2.0 * (strip + HAIRLINE),
        }
    }

    /// The height of the waveforms and the decks: all that a mix plays with.
    pub fn board(&self) -> f32 {
        self.strips() + self.decks
    }

    /// The middle of an edge, down or across the window.
    fn place_of(&self, edge: Edge, window: Size<Pixels>) -> f32 {
        let center = f32::from(window.width) / 2.0;
        let waveforms = BAR + self.strips();
        match edge {
            Edge::Waveforms => waveforms - HAIRLINE / 2.0,
            Edge::Decks => waveforms + self.decks + HAIRLINE / 2.0,
            Edge::MixerLeft => center - (self.mixer + HAIRLINE) / 2.0,
            Edge::MixerRight => center + (self.mixer + HAIRLINE) / 2.0,
        }
    }

    /// The size of what an edge resizes.
    pub fn size_at(&self, edge: Edge) -> f32 {
        match edge {
            Edge::Waveforms => self.strip,
            Edge::Decks => self.decks,
            Edge::MixerLeft | Edge::MixerRight => self.mixer,
        }
    }

    /// Whether what an edge resizes is closed.
    fn is_closed_at(&self, edge: Edge) -> bool {
        match edge {
            Edge::Decks => self.library == 0.0,
            _ => self.size_at(edge) == 0.0,
        }
    }

    /// Part of the way from these to others.
    fn toward(&self, to: &Self, along: f32, window: Size<Pixels>) -> Self {
        let between = |from: f32, to: f32| (from + (to - from) * along).round();
        let mut panels = Self {
            strip: between(self.strip, to.strip),
            decks: 0.0,
            mixer: between(self.mixer, to.mixer),
            library: between(self.library, to.library),
        };
        let line = if panels.library > 0.0 { HAIRLINE } else { 0.0 };
        panels.decks = Layout::height(window) - panels.strips() - panels.library - line;
        panels
    }
}

/// Panels on their way to where they are now meant to be.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settling {
    from: Panels,
    along: Glide,
}

/// `least` wins if the two disagree.
fn within(size: f32, least: f32, most: f32) -> f32 {
    size.min(most).max(least).round()
}

fn stay_closed(size: f32, least: f32, most: f32) -> f32 {
    match size {
        0.0 => 0.0,
        size => within(size, least, most),
    }
}

/// Jumps to the original size when near enough to it.
fn snap(size: f32, original: f32, reach: f32) -> f32 {
    if (size - original).abs() <= reach {
        original
    } else {
        size
    }
}

/// Closes what is pulled well below the least it can be.
fn close(size: f32, least: f32) -> f32 {
    if size < least / 2.0 { 0.0 } else { size }
}

impl Layout {
    /// What the panels and the lines between them have to share.
    fn height(window: Size<Pixels>) -> f32 {
        f32::from(window.height) - BAR
    }

    /// With the line over it.
    fn least_library(&self) -> f32 {
        match self.library_open {
            true => LEAST_LIBRARY + HAIRLINE,
            false => 0.0,
        }
    }

    fn most_strip(&self, window: Size<Pixels>) -> f32 {
        let room = Self::height(window) - self.least_library() - LEAST_DECK_HEIGHT;
        (room / 2.0 - HAIRLINE).floor()
    }

    fn most_mixer(window: Size<Pixels>) -> f32 {
        f32::from(window.width) - 2.0 * (LEAST_DECK_WIDTH + HAIRLINE)
    }

    pub fn fit(&self, window: Size<Pixels>) -> Panels {
        let mut panels = Panels {
            strip: stay_closed(self.strip, LEAST_STRIP, self.most_strip(window)),
            decks: 0.0,
            mixer: stay_closed(self.mixer, LEAST_MIXER, Self::most_mixer(window)),
            library: 0.0,
        };
        let room = Self::height(window) - panels.strips();
        let most = room - self.least_library();
        let wanted = if self.library_open { self.decks } else { most };
        panels.decks = within(wanted, LEAST_DECK_HEIGHT, most);
        if self.library_open {
            panels.library = (room - panels.decks - HAIRLINE).max(1.0);
        }
        panels
    }

    /// Moves an edge as near to `place` as it can go.
    fn pull(&mut self, edge: Edge, place: f32, window: Size<Pixels>) {
        let original = Self::default();
        match edge {
            Edge::Waveforms => {
                let strip = (place + HAIRLINE / 2.0 - BAR) / 2.0 - HAIRLINE;
                let strip = close(snap(strip, original.strip, SNAP / 2.0), LEAST_STRIP);
                self.strip = stay_closed(strip, LEAST_STRIP, self.most_strip(window));
            }
            Edge::Decks => {
                let strips = self.fit(window).strips();
                let decks = place - HAIRLINE / 2.0 - BAR - strips;
                let room = Self::height(window) - strips;
                self.library_open = room - decks > LEAST_LIBRARY / 2.0;
                if self.library_open {
                    let decks = snap(decks, original.decks, SNAP);
                    self.decks = within(decks, LEAST_DECK_HEIGHT, room - self.least_library());
                }
            }
            Edge::MixerLeft | Edge::MixerRight => {
                let from_center = (place - f32::from(window.width) / 2.0).abs();
                let mixer = snap(2.0 * from_center - HAIRLINE, original.mixer, 2.0 * SNAP);
                let mixer = close(mixer, LEAST_MIXER);
                self.mixer = stay_closed(mixer, LEAST_MIXER, Self::most_mixer(window));
            }
        }
    }

    fn reset(&mut self, edge: Edge) {
        let original = Self::default();
        match edge {
            Edge::Waveforms => self.strip = original.strip,
            Edge::Decks => {
                self.decks = original.decks;
                self.library_open = true;
            }
            Edge::MixerLeft | Edge::MixerRight => self.mixer = original.mixer,
        }
    }
}

impl DjView {
    /// Where the panels are meant to be.
    pub fn panels(&self) -> Panels {
        self.layout.fit(self.window_size)
    }

    /// Whether one is still opening or closing.
    pub(crate) fn is_settling(&self) -> bool {
        self.settling.is_some()
    }

    /// Where the panels are, on their way there. To be called once before drawing.
    pub(crate) fn settle_panels(&mut self) -> Panels {
        let panels = self.panels();
        let Some(Settling { from, along }) = self.settling else {
            return panels;
        };
        let along = along.place(&self.motion);
        if along >= 1.0 {
            self.settling = None;
            return panels;
        }
        from.toward(&panels, along, self.window_size)
    }

    fn begin_settling(&mut self) {
        let mut along = Glide::at(0.0);
        along.go(1.0, &self.motion);
        self.settling = Some(Settling {
            from: self.shown,
            along,
        });
    }

    /// Opens the pane at the bottom, if it is closed.
    pub(crate) fn open_library(&mut self, cx: &mut Context<Self>) {
        if !self.layout.library_open {
            self.layout.library_open = true;
            self.begin_settling();
            self.save_state(cx);
        }
    }

    fn grip_edge(&mut self, edge: Edge, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let place = self.panels().place_of(edge, self.window_size);
        self.grip = Some(Grip::Edge {
            edge,
            offset: place - edge.along(pointer),
        });
        cx.notify();
    }

    /// Follows the hand, but opens and closes by itself.
    pub(crate) fn pull_edge(
        &mut self,
        edge: Edge,
        offset: f32,
        pointer: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let place = edge.along(pointer) + offset;
        let was_closed = self.panels().is_closed_at(edge);
        self.layout.pull(edge, place, self.window_size);
        if self.panels().is_closed_at(edge) != was_closed {
            self.begin_settling();
        }
        cx.notify();
    }

    /// The line between two panels, which can be dragged from a little way off. Double clicked, it goes
    /// back where it was to begin with.
    pub(crate) fn edge(&self, edge: Edge, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const REACH: f32 = 8.0;
        const LINE: f32 = 2.0;
        const HANDLE: f32 = 40.0;

        let control = Control::Edge(edge);
        let held = matches!(self.grip, Some(Grip::Edge { edge: held, .. }) if held == edge);
        let is_worked = held || self.is_pointed(control);
        let glow = self.motion.glow(control, Glow::Pointed, is_worked);
        let closed = self.panels().is_closed_at(edge);
        let color = if held { theme::text() } else { theme::muted() };
        let line = |long: bool| {
            let line = div().absolute().rounded_full();
            let middle = px((REACH - LINE) / 2.0);
            match (edge.is_upright(), long) {
                (true, true) => line.left(middle).w(px(LINE)).h_full(),
                (false, true) => line.top(middle).h(px(LINE)).w_full(),
                (true, false) => line.w(px(LINE)).h(px(HANDLE)),
                (false, false) => line.h(px(LINE)).w(px(HANDLE)),
            }
        };
        // The pointer may leave the edge while dragging it.
        let keep_cursor = held.then(|| {
            canvas(
                |_, _, _| {},
                move |_, (), window, _| window.set_window_cursor_style(edge.cursor()),
            )
            .absolute()
            .size_0()
        });
        let place = self.shown.place_of(edge, self.window_size);
        let beside = match edge {
            // With nothing between them, each still has a place of its own.
            Edge::MixerLeft if closed => REACH,
            Edge::MixerRight if closed => 0.0,
            // Not over what is in the title bar.
            Edge::Waveforms if closed => 0.0,
            _ => REACH / 2.0,
        };
        let across = f32::from(self.window_size.height) - REACH;
        let place = match edge.is_upright() {
            true => place - beside,
            // The bottom of the window is an edge too, once the library is closed.
            false => (place - beside).min(across),
        };
        let top = BAR + self.shown.strips();
        self.area(control, cx)
            .absolute()
            .map(|area| match edge.is_upright() {
                true => area
                    .left(px(place))
                    .w(px(REACH))
                    .top(px(top))
                    .h(px(self.shown.decks)),
                false => area.top(px(place)).h(px(REACH)).left_0().w_full(),
            })
            .block_mouse_except_scroll()
            .flex()
            .items_center()
            .justify_center()
            .cursor(edge.cursor())
            .when(glow > 0.0, |area| {
                area.child(line(true).bg(color.opacity(glow)))
            })
            // Something closed leaves a handle to open it by.
            .when(closed, |area| area.child(line(false).bg(theme::muted())))
            .children(keep_cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        view.layout.reset(edge);
                        view.begin_settling();
                        view.save_state(cx);
                        cx.notify();
                    } else {
                        view.grip_edge(edge, event.position, cx);
                    }
                }),
            )
    }
}
