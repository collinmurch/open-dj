//! How the window is shared out between its panels.

use crate::{
    Control, DjView, theme,
    view::Grip,
    widgets::{HEADING, PANEL_INSET},
};
use gpui::{
    Context, CursorStyle, IntoElement, MouseButton, MouseDownEvent, Pixels, Point, Size, canvas,
    div, prelude::*, px,
};
use serde::{Deserialize, Serialize};

/// Around the window's contents, and between its panels.
pub const GAP: f32 = 8.0;
pub const BETWEEN_STRIPS: f32 = 2.0;

const LEAST_STRIP: f32 = 32.0;
const LEAST_DECK_HEIGHT: f32 = 180.0;
/// Any narrower, and the words on its buttons meet their keys.
const LEAST_DECK_WIDTH: f32 = 311.0;
const LEAST_MIXER: f32 = 462.0;
/// Its heading always shows, as that is where problems are reported and outputs are chosen.
const CLOSED_LIBRARY: f32 = HEADING + 2.0 * PANEL_INSET;
/// Room for one row.
const LEAST_LIBRARY: f32 = CLOSED_LIBRARY + 38.0;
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
            mixer: 500.0,
            library_open: true,
        }
    }
}

/// The sizes that fit the window. The library has whatever height is left.
#[derive(Clone, Copy, Debug)]
pub struct Panels {
    pub strip: f32,
    pub decks: f32,
    pub mixer: f32,
    pub library_open: bool,
}

impl Panels {
    fn strips(&self) -> f32 {
        match self.strip {
            0.0 => 0.0,
            strip => 2.0 * strip + BETWEEN_STRIPS,
        }
    }

    /// The middle of an edge, down or across the window.
    fn place_of(&self, edge: Edge, window: Size<Pixels>) -> f32 {
        let center = f32::from(window.width) / 2.0;
        let waveforms = GAP + self.strips() + GAP / 2.0;
        match edge {
            Edge::Waveforms => waveforms,
            Edge::Decks => waveforms + GAP + self.decks,
            Edge::MixerLeft => center - (self.mixer + GAP) / 2.0,
            Edge::MixerRight => center + (self.mixer + GAP) / 2.0,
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
            Edge::Decks => !self.library_open,
            _ => self.size_at(edge) == 0.0,
        }
    }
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
    /// What the panels and the edges between them have to share.
    fn height(window: Size<Pixels>) -> f32 {
        f32::from(window.height) - 4.0 * GAP
    }

    fn least_library(&self) -> f32 {
        match self.library_open {
            true => LEAST_LIBRARY,
            false => CLOSED_LIBRARY,
        }
    }

    fn most_strip(&self, window: Size<Pixels>) -> f32 {
        let room = Self::height(window) - self.least_library() - LEAST_DECK_HEIGHT;
        ((room - BETWEEN_STRIPS) / 2.0).floor()
    }

    fn most_mixer(window: Size<Pixels>) -> f32 {
        f32::from(window.width) - 4.0 * GAP - 2.0 * LEAST_DECK_WIDTH
    }

    pub fn fit(&self, window: Size<Pixels>) -> Panels {
        let mut panels = Panels {
            strip: stay_closed(self.strip, LEAST_STRIP, self.most_strip(window)),
            decks: 0.0,
            mixer: stay_closed(self.mixer, LEAST_MIXER, Self::most_mixer(window)),
            library_open: self.library_open,
        };
        let room = Self::height(window) - panels.strips() - self.least_library();
        let wanted = if self.library_open { self.decks } else { room };
        panels.decks = within(wanted, LEAST_DECK_HEIGHT, room);
        panels
    }

    /// Moves an edge as near to `place` as it can go.
    fn pull(&mut self, edge: Edge, place: f32, window: Size<Pixels>) {
        let original = Self::default();
        match edge {
            Edge::Waveforms => {
                let strips = place - GAP - GAP / 2.0;
                let strip = (strips - BETWEEN_STRIPS) / 2.0;
                let strip = close(snap(strip, original.strip, SNAP / 2.0), LEAST_STRIP);
                self.strip = stay_closed(strip, LEAST_STRIP, self.most_strip(window));
            }
            Edge::Decks => {
                let panels = self.fit(window);
                let decks = place - panels.place_of(Edge::Waveforms, window) - GAP;
                let room = Self::height(window) - panels.strips();
                self.library_open = room - decks > (CLOSED_LIBRARY + LEAST_LIBRARY) / 2.0;
                if self.library_open {
                    let decks = snap(decks, original.decks, SNAP);
                    self.decks = within(decks, LEAST_DECK_HEIGHT, room - LEAST_LIBRARY);
                }
            }
            Edge::MixerLeft | Edge::MixerRight => {
                let from_center = (place - f32::from(window.width) / 2.0).abs();
                let mixer = snap(2.0 * from_center - GAP, original.mixer, 2.0 * SNAP);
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
    pub fn panels(&self) -> Panels {
        self.layout.fit(self.window_size)
    }

    fn grip_edge(&mut self, edge: Edge, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let place = self.panels().place_of(edge, self.window_size);
        self.grip = Some(Grip::Edge {
            edge,
            offset: place - edge.along(pointer),
        });
        cx.notify();
    }

    pub(crate) fn pull_edge(
        &mut self,
        edge: Edge,
        offset: f32,
        pointer: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let place = edge.along(pointer) + offset;
        self.layout.pull(edge, place, self.window_size);
        cx.notify();
    }

    /// The gap between two panels, which can be dragged. Double clicked, it goes back where it was
    /// to begin with.
    pub(crate) fn edge(&self, edge: Edge, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const LINE: f32 = 2.0;
        const HANDLE: f32 = 40.0;

        let control = Control::Edge(edge);
        let held = matches!(self.grip, Some(Grip::Edge { edge: held, .. }) if held == edge);
        let pointed = self.grip.is_none() && self.hovered == Some(control);
        let closed = self.panels().is_closed_at(edge);
        let line = div()
            .rounded_full()
            .bg(if held { theme::text() } else { theme::muted() })
            .map(|line| match (edge.is_upright(), held || pointed) {
                (true, true) => line.w(px(LINE)).h_full(),
                (false, true) => line.h(px(LINE)).w_full(),
                (true, false) => line.w(px(LINE)).h(px(HANDLE)),
                (false, false) => line.h(px(LINE)).w(px(HANDLE)),
            });
        // The pointer may leave the edge while dragging it.
        let keep_cursor = held.then(|| {
            canvas(
                |_, _, _| {},
                move |_, (), window, _| window.set_window_cursor_style(edge.cursor()),
            )
            .absolute()
            .size_0()
        });
        self.area(control, cx)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor(edge.cursor())
            .map(|area| match edge.is_upright() {
                true => area.w(px(GAP)).h_full(),
                false => area.h(px(GAP)).w_full(),
            })
            // Something closed leaves a handle to open it by.
            .when(held || pointed || closed, |area| area.child(line))
            .children(keep_cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        view.layout.reset(edge);
                        view.save_settings(cx);
                        cx.notify();
                    } else {
                        view.grip_edge(edge, event.position, cx);
                    }
                }),
            )
    }
}
