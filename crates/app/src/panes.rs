//! Every pane is drawn here, and so are the edges that it is resized, closed and opened by.

use crate::{
    Control, DjView,
    layout::{Edge, Layout, Pane, Panes, Side},
    motion::{Glide, Glow, Motion},
    pointer::Grip,
    theme::{self, HAIRLINE},
};
use engine::DeckId;
use gpui::{
    Context, CursorStyle, Div, IntoElement, Length, MouseButton, MouseDownEvent, Pixels, Point,
    Size, canvas, deferred, div, prelude::*, px, relative,
};

/// Panes on their way to where they are now meant to be.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settling {
    from: Panes,
    along: Glide,
}

pub(crate) struct Arrangement {
    layout: Layout,
    settling: Option<Settling>,
    /// The panes as last drawn.
    shown: Panes,
    /// How big it was then.
    window: Size<Pixels>,
}

impl Arrangement {
    pub(crate) fn new(layout: Layout, window: Size<Pixels>) -> Self {
        Self {
            settling: None,
            shown: layout.fit(window),
            layout,
            window,
        }
    }

    pub(crate) fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Whether a pane is meant to be open.
    pub(crate) fn is_open(&self, pane: Pane) -> bool {
        self.layout.is_open(pane)
    }

    /// The room inside a pane as last drawn.
    pub(crate) fn size(&self, pane: Pane) -> f32 {
        self.shown.size(pane)
    }

    /// Of the window.
    pub(crate) fn width(&self) -> Pixels {
        self.window.width
    }

    /// Whether a pane is still opening or closing.
    pub(crate) fn is_settling(&self) -> bool {
        self.settling.is_some()
    }

    /// Moves the panes on towards where they are meant to be. To be called once before drawing.
    pub(crate) fn begin(&mut self, window: Size<Pixels>, motion: &Motion) {
        self.window = window;
        self.shown = self.layout.fit(window);
        if let Some(Settling { from, along }) = self.settling {
            match along.place(motion) {
                along if along < 1.0 => self.shown = from.toward(&self.shown, along),
                _ => self.settling = None,
            }
        }
    }

    fn settle(&mut self, motion: &Motion) {
        let mut along = Glide::at(0.0);
        along.go(1.0, motion);
        self.settling = Some(Settling {
            from: self.shown,
            along,
        });
    }
}

impl DjView {
    /// Where the panes are meant to be.
    pub fn panes(&self) -> Panes {
        self.arrangement.layout.fit(self.arrangement.window)
    }

    pub(crate) fn open_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        if !self.arrangement.layout.is_open(pane) {
            self.arrangement.layout.open(pane);
            self.arrangement.settle(&self.motion);
            self.save_state(cx);
        }
    }

    fn reset_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        self.arrangement.layout.reset(pane);
        self.arrangement.settle(&self.motion);
        self.save_state(cx);
        cx.notify();
    }

    /// Follows the hand, but opens and closes by itself.
    pub(crate) fn pull_edge(
        &mut self,
        edge: Edge,
        from: f32,
        by: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let was_open = self.arrangement.layout.is_open(edge.pane());
        self.arrangement
            .layout
            .pull(edge, from, by, self.arrangement.window);
        if self.arrangement.layout.is_open(edge.pane()) != was_open {
            self.arrangement.settle(&self.motion);
        }
        cx.notify();
    }

    /// The waveforms and the decks: all that a mix plays with.
    pub(crate) fn board(&self, cx: &mut Context<Self>) -> Div {
        let [a, b] = DeckId::ALL.map(|id| self.deck_panel(id, cx));
        let decks = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(a)
            .child(self.pane(Pane::Mixer, |cx| self.mixer_panel(cx), cx))
            .child(b);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.pane(Pane::Waveforms, |cx| self.waveforms(cx), cx))
            .child(decks)
            .children(self.mix_drop_target(cx))
    }

    /// The tabs, and the list that the chosen one is for.
    pub(crate) fn library(&self, has_moved: bool, cx: &mut Context<Self>) -> Div {
        let inside = |cx: &mut Context<Self>| {
            div()
                .size_full()
                .flex()
                .child(self.pane(Pane::Sidebar, |cx| self.sidebar(cx), cx))
                .child(self.list(has_moved, cx))
        };
        self.pane(Pane::Library, inside, cx)
    }

    /// A pane with what is in it, which is not made while it is closed, and its edges.
    fn pane<E: IntoElement>(
        &self,
        pane: Pane,
        content: impl FnOnce(&mut Context<Self>) -> E,
        cx: &mut Context<Self>,
    ) -> Div {
        let extent = px(self.arrangement.shown.extent(pane));
        let least = px(pane.least_inside());
        let is_across = pane.edges().any(|edge| edge.side().is_upright());
        let content = self.arrangement.shown.is_open(pane).then(|| {
            // While it opens or closes it is uncovered, not squeezed.
            div()
                .flex_none()
                .size_full()
                .map(|inside| match is_across {
                    true => inside.min_w(least),
                    false => inside.min_h(least),
                })
                .child(content(cx))
        });
        let frame = div()
            .size_full()
            .overflow_hidden()
            .flex()
            // It opens from its middle if it has an edge on either side.
            .when(pane.edges().count() == 2, |frame| frame.justify_center())
            .border_color(theme::hairline())
            .children(content);
        let line = px(HAIRLINE);
        let frame = pane.edges().fold(frame, |frame, edge| match edge.side() {
            _ if extent == px(0.0) => frame,
            Side::Top => frame.border_t(line),
            Side::Bottom => frame.border_b(line),
            Side::Left => frame.border_l(line),
            Side::Right => frame.border_r(line),
        });
        // Over the panes on both sides.
        let edges = pane.edges().map(|edge| deferred(self.edge(edge, cx)));
        div()
            .relative()
            .flex_none()
            .map(|whole| match is_across {
                true => whole.w(extent).h_full(),
                false => whole.h(extent).w_full(),
            })
            .child(frame)
            .children(edges.collect::<Vec<_>>())
    }

    /// The line at a side of a pane, which can be dragged from a little way off. Double clicked, the
    /// pane goes back to how it was to begin with.
    fn edge(&self, edge: Edge, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const REACH: f32 = 8.0;
        const LINE: f32 = 2.0;
        const HANDLE: f32 = 40.0;

        let control = Control::Edge(edge);
        let is_upright = edge.side().is_upright();
        let cursor = match is_upright {
            true => CursorStyle::ResizeLeftRight,
            false => CursorStyle::ResizeUpDown,
        };
        let is_held =
            matches!(self.pointer.grip(), Some(Grip::Edge { edge: held, .. }) if held == edge);
        let is_worked = is_held || self.pointer.is_on(control);
        let glow = self.motion.glow(control, Glow::Pointed, is_worked);
        let is_open = self.arrangement.layout.is_open(edge.pane());
        let color = if is_held {
            theme::text()
        } else {
            theme::muted()
        };
        let line = |length: Length| {
            let line = div().absolute().rounded_full();
            match is_upright {
                true => line.w(px(LINE)).h(length),
                false => line.h(px(LINE)).w(length),
            }
        };
        // The pointer may leave the edge while dragging it.
        let keep_cursor = is_held.then(|| {
            canvas(
                |_, _, _| {},
                move |_, (), window, _| window.set_window_cursor_style(cursor),
            )
            .absolute()
            .size_0()
        });
        // Around the line, or if there is nothing on the other side of that, next to it.
        let beyond = px(match is_open {
            true => (HAIRLINE - REACH) / 2.0,
            false => -REACH,
        });
        self.area(control, cx)
            .absolute()
            .map(|area| match is_upright {
                true => area.top_0().h_full().w(px(REACH)),
                false => area.left_0().w_full().h(px(REACH)),
            })
            .map(|area| match edge.side() {
                Side::Top => area.top(beyond),
                Side::Bottom => area.bottom(beyond),
                Side::Left => area.left(beyond),
                Side::Right => area.right(beyond),
            })
            // What is dragged can be dropped here as anywhere else.
            .when(self.pointer.cargo().is_none(), |area| {
                area.block_mouse_except_scroll()
            })
            .flex()
            .items_center()
            .justify_center()
            .cursor(cursor)
            .when(glow > 0.0, |area| {
                area.child(line(relative(1.0).into()).bg(color.opacity(glow)))
            })
            // Something closed leaves a handle to open it by.
            .when(!is_open, |area| {
                area.child(line(px(HANDLE).into()).bg(theme::muted()))
            })
            .children(keep_cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        view.reset_pane(edge.pane(), cx);
                    } else {
                        view.pointer.take(Grip::Edge {
                            edge,
                            from: view.panes().size_at(edge),
                            at: event.position,
                        });
                        cx.notify();
                    }
                }),
            )
    }
}
