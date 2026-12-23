//! The parts every panel is built from.

use crate::{Control, DjView, keys, theme, view::Grip};
use gpui::{
    Context, Div, FontWeight, Hsla, MouseButton, MouseDownEvent, SharedString, Stateful, Svg,
    canvas, div, prelude::*, px, relative, svg,
};

/// How long a slider's handle is, along its slider.
pub const HANDLE: f32 = 14.0;

const PANEL_BORDER: f32 = 1.0;
const PANEL_PADDING: f32 = 12.0;
/// From a panel's outside to what is in it.
pub const PANEL_INSET: f32 = PANEL_BORDER + PANEL_PADDING;

/// The height of the library's heading.
pub const HEADING: f32 = 26.0;

pub enum Face {
    Text(SharedString),
    Icon(&'static str),
}

impl DjView {
    /// An element that is `control`, and knows where it is drawn.
    pub(crate) fn place(&self, control: Control) -> Stateful<Div> {
        let bounds = self.bounds.clone();
        let locate = canvas(
            move |area, _, _| {
                bounds.borrow_mut().insert(control, area);
            },
            |_, (), _, _| {},
        );
        div()
            .id(SharedString::from(control.to_string()))
            .relative()
            .child(locate.absolute().top_0().left_0().size_full())
    }

    /// A `place` that also knows when it is pointed at.
    pub(crate) fn area(&self, control: Control, cx: &mut Context<Self>) -> Stateful<Div> {
        self.place(control)
            .on_hover(cx.listener(move |view, inside, _, cx| {
                if let Control::Row(index) = control {
                    // Still so over the buttons on it.
                    if *inside {
                        view.pointed_row = Some(index);
                    } else if view.pointed_row == Some(index) {
                        view.pointed_row = None;
                    }
                }
                if *inside {
                    view.hovered = Some(control);
                } else if view.hovered == Some(control) {
                    view.hovered = None;
                }
                cx.notify();
            }))
    }

    /// Acts as it goes down, not as it comes up: timing matters on a deck.
    pub(crate) fn button(
        &self,
        control: Control,
        face: Face,
        accent: Hsla,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let lit = control.is_on(&self.snapshot).unwrap_or_default();
        let (background, ink) = match lit {
            true => (accent, theme::background()),
            false => (theme::raised(), theme::text()),
        };
        let hovered = match lit {
            true => accent.blend(gpui::white().opacity(0.25)),
            false => theme::hovered(),
        };
        let shown = self.is_shown_by_mix(control);
        let hint = keys::key_for(control, self.chord).map(|key| {
            key_hint(key, ink.opacity(0.5))
                .absolute()
                // Clear of the word, however narrow the button.
                .top(px(1.0))
                .right(px(4.0))
        });
        self.area(control, cx)
            .flex_1()
            .min_w_0()
            .h(px(34.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .cursor_pointer()
            .bg(background)
            .when(shown, |button| {
                button.border_2().border_color(gpui::white())
            })
            .hover(|style| style.bg(hovered))
            .active(|style| style.bg(accent.opacity(0.6)))
            .map(|button| match face {
                Face::Text(label) => button.child(
                    div()
                        .min_w_0()
                        .text_size(px(12.0))
                        // Two words share a narrow button as two lines.
                        .line_height(px(13.0))
                        .text_center()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink)
                        .child(label),
                ),
                Face::Icon(name) => button.child(icon(name, 14.0, ink)),
            })
            .children(hint)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    view.grip = Some(Grip::Button(control));
                    view.press(control, cx);
                }),
            )
    }

    /// Something that slides, however it is drawn.
    pub(crate) fn slider_area(&self, control: Control, cx: &mut Context<Self>) -> Stateful<Div> {
        self.area(control, cx).cursor_pointer().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                match control.resting_fraction() {
                    Some(rest) if event.click_count == 2 => view.slide(control, rest, cx),
                    _ => view.grip_slider(control, event.position, cx),
                }
            }),
        )
    }

    /// Filled from where it rests to where it is. Its caption is its value while in use.
    pub(crate) fn slider(
        &self,
        control: Control,
        label: &'static str,
        accent: Hsla,
        cx: &mut Context<Self>,
    ) -> Div {
        const GROOVE: f32 = 4.0;
        const BREADTH: f32 = 24.0;

        let gripped =
            matches!(self.grip, Some(Grip::Slider { control: held, .. }) if held == control);
        let ridden = self.rides.iter().any(|ride| ride.control == control);
        let shown = self.is_shown_by_mix(control);
        let in_use =
            shown || gripped || ridden || (self.grip.is_none() && self.hovered == Some(control));
        let fraction = control.fraction(&self.snapshot).unwrap_or_default();
        let rest = match control.resting_fraction() {
            Some(rest) if rest < 1.0 => rest,
            _ => 0.0,
        };
        let (low, high) = (fraction.min(rest), fraction.max(rest));
        let fill_color = if in_use { accent } else { accent.opacity(0.6) };
        let handle_color = if in_use { gpui::white() } else { theme::text() };

        let groove = div().absolute().rounded_sm().bg(theme::raised());
        let fill = div().absolute().bg(fill_color);
        // The key is on the part it moves.
        let key = keys::key_for(control, self.chord).map(|key| key_hint(key, theme::background()));
        let handle = div()
            .absolute()
            .rounded_sm()
            .bg(handle_color)
            .flex()
            .items_center()
            .justify_center()
            .children(key);
        let inset = px((BREADTH - GROOVE) / 2.0);
        let half = px(HANDLE / 2.0);
        let area = self.slider_area(control, cx);
        let track = if control.is_horizontal() {
            let travel = div().absolute().left(half).right(half).h_full();
            area.w_full().h(px(BREADTH)).child(
                travel
                    .child(groove.top(inset).h(px(GROOVE)).w_full())
                    .child(
                        fill.top(inset)
                            .h(px(GROOVE))
                            .left(relative(low))
                            .w(relative(high - low)),
                    )
                    .child(
                        handle
                            .left(relative(fraction))
                            .ml(-half)
                            .w(px(HANDLE))
                            .h_full(),
                    ),
            )
        } else {
            let travel = div().absolute().top(half).bottom(half).w_full();
            area.w(px(BREADTH)).flex_1().child(
                travel
                    .child(groove.left(inset).w(px(GROOVE)).h_full())
                    .child(
                        fill.left(inset)
                            .w(px(GROOVE))
                            .bottom(relative(low))
                            .h(relative(high - low)),
                    )
                    .child(
                        handle
                            .top(relative(1.0 - fraction))
                            .mt(-half)
                            .h(px(HANDLE))
                            .w_full(),
                    ),
            )
        };
        let value = control.value(&self.snapshot).filter(|_| in_use);
        let caption = div()
            .text_size(px(10.0))
            .whitespace_nowrap()
            .map(|caption| match value {
                Some(value) => caption.text_color(theme::text()).child(value),
                None => caption.text_color(theme::muted()).child(label),
            });
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .map(|column| match control.is_horizontal() {
                true => column.w_full(),
                // As wide as any value, so nothing moves when the caption changes.
                false => column.h_full().w(px(36.0)),
            })
            .when(shown, |column| column.rounded_md().bg(accent.opacity(0.25)))
            .child(track)
            .child(caption)
    }
}

/// The small letter that says which key does this.
pub fn key_hint(key: &'static str, color: Hsla) -> Div {
    let hint = div()
        .text_size(px(9.0))
        .line_height(px(9.0))
        .font_family(theme::NUMBER_FONT)
        .text_color(color);
    match key {
        // Drawn as on a keyboard, and the word would not fit.
        "space" => hint
            .w(px(8.0))
            .h(px(4.0))
            .border_color(color)
            .border_l_1()
            .border_r_1()
            .border_b_1(),
        _ => hint.child(key),
    }
}

pub fn panel() -> Div {
    div()
        .p(px(PANEL_PADDING))
        .rounded_lg()
        .border(px(PANEL_BORDER))
        .border_color(theme::panel())
        .bg(theme::panel())
}

pub fn icon(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .flex_none()
        .text_color(color)
}

pub fn number(value: impl Into<SharedString>) -> Div {
    div().font_family(theme::NUMBER_FONT).child(value.into())
}

pub fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0) as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}
