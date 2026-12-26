//! The parts everything is built from. There is one of each, so that all of a kind look and act alike.

use crate::{
    Control, DjView, keys,
    motion::{Glow, PATIENCE},
    theme,
    view::Grip,
};
use gpui::{
    AnyView, App, Context, Div, FontWeight, Hsla, MouseButton, MouseDownEvent, Pixels, Role,
    SharedString, Stateful, Svg, Toggled, Window, canvas, div, prelude::*, px, relative, svg,
};

/// How long a slider's handle is, along its slider.
pub const HANDLE: f32 = 14.0;

pub enum Face {
    Text(SharedString),
    Icon(&'static str),
    /// Both, for what has a state besides being on or off.
    Both(&'static str, SharedString),
}

/// What something is, and how to work it from the keyboard.
struct Tip(Control);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let Self(control) = self;
        let how = keys::how_to(*control);
        floating()
            .px_2()
            .py_1()
            .flex()
            .gap_2()
            .font_family(theme::TEXT_FONT)
            .text_size(theme::LABEL)
            .text_color(theme::text())
            .child(control.title())
            .children(how.map(|how| div().text_color(theme::muted()).child(how)))
    }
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
                if control.has_buttons() {
                    if *inside {
                        view.pointed_row = Some(control);
                    } else if view.pointed_row == Some(control) {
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

    /// An `area` that is worked, which says what it is to those who wait over it or cannot see it.
    pub(crate) fn worked(
        &self,
        control: Control,
        role: Role,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.area(control, cx)
            .role(role)
            .aria_label(control.title())
            .when_some(keys::key_for(control, None), |area, key| {
                area.aria_keyshortcuts(key)
            })
            .tooltip(move |_: &mut Window, cx: &mut App| -> AnyView {
                cx.new(|_| Tip(control)).into()
            })
            .tooltip_show_delay(PATIENCE)
    }

    pub(crate) fn is_held(&self, control: Control) -> bool {
        matches!(self.grip, Some(Grip::Button(held) | Grip::Slider { control: held, .. }) if held == control)
    }

    /// Whether the pointer is on it, and not busy with something else.
    pub(crate) fn is_pointed(&self, control: Control) -> bool {
        self.hovered == Some(control) && (self.grip.is_none() || self.is_held(control))
    }

    /// `plain`, or `pointed` while the pointer is on it.
    pub(crate) fn shade(&self, control: Control, plain: Hsla, pointed: Hsla) -> Hsla {
        let glow = Glow::Pointed;
        let glow = self.motion.glow(control, glow, self.is_pointed(control));
        plain.blend(pointed.opacity(glow))
    }

    /// Around whatever the mix is moving, whichever control that is.
    pub(crate) fn mix_ring(&self, control: Control, corners: Pixels) -> Option<Div> {
        let is_shown = self.is_shown_by_mix(control);
        let glow = self.motion.glow(control, Glow::Performed, is_shown);
        (glow > 0.0).then(|| ring(theme::text().opacity(glow), corners))
    }

    /// Acts as it goes down, not as it comes up: timing matters on a deck.
    pub(crate) fn button(
        &self,
        control: Control,
        face: Face,
        accent: Hsla,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let on = control.is_on(&self.snapshot);
        let is_lit = on.unwrap_or_default();
        let (plain, pointed, ink) = match is_lit {
            true => {
                let pointed = accent.blend(theme::bright().opacity(0.25));
                (accent, pointed, theme::ink())
            }
            false => (theme::raised(), theme::hovered(), theme::text()),
        };
        let pressed = self
            .motion
            .glow(control, Glow::Pressed, self.is_held(control));
        let background = self
            .shade(control, plain, pointed)
            .blend(theme::bright().opacity(0.3 * pressed));
        let hint = keys::key_for(control, self.chord).map(|key| {
            key_hint(key, ink.opacity(0.7))
                .absolute()
                // Clear of the word, however narrow the button.
                .top(px(1.0))
                .right(px(4.0))
        });
        let word = |label: SharedString| {
            div()
                .min_w_0()
                .text_size(theme::LABEL)
                // Two words share a narrow button as two lines.
                .line_height(px(13.0))
                .text_center()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .child(label)
        };
        self.worked(control, Role::Button, cx)
            .when_some(on, |button, on| button.aria_toggled(Toggled::from(on)))
            .flex_1()
            .min_w_0()
            .h(theme::PAD)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(3.0))
            .rounded(theme::ROUND)
            .bg(background)
            .map(|button| match face {
                Face::Text(label) => button.child(word(label)),
                Face::Icon(name) => button.child(icon(name, 14.0, ink)),
                Face::Both(name, label) => button.child(icon(name, 11.0, ink)).child(word(label)),
            })
            .children(hint)
            .children(self.mix_ring(control, theme::ROUND))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    view.grip = Some(Grip::Button(control));
                    view.press(control, cx);
                }),
            )
    }

    /// A button in the title bar, or floating. It acts as it is let go, as the system's do.
    pub(crate) fn plain_button(
        &self,
        control: Control,
        face: Face,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (name, label) = match face {
            Face::Text(label) => (None, Some(label)),
            Face::Icon(name) => (Some(name), None),
            Face::Both(name, label) => (Some(name), Some(label)),
        };
        self.worked(control, Role::Button, cx)
            .h(theme::BUTTON)
            .max_w(px(220.0))
            .px_2()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .rounded(theme::ROUND)
            .text_size(theme::BODY)
            .bg(self.shade(control, theme::raised(), theme::hovered()))
            .active(|style| style.bg(theme::handle()))
            .children(name.map(|name| icon(name, 13.0, theme::muted())))
            .children(label.map(|label| div().truncate().child(label)))
            // What is under it would take this for a press of its own.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }

    /// Whether a row is the one with buttons on it: the one pointed at, or else the one selected.
    pub(crate) fn is_row_in_hand(&self, row: Control, is_selected: bool) -> bool {
        match self.pointed_row {
            // A tab is not in the list.
            Some(Control::Tab(_)) | None => is_selected,
            Some(pointed) => pointed == row,
        }
    }

    /// A small button on a row, which it selects first, as it is for what is there. `key` works it.
    pub(crate) fn row_button(
        &self,
        row: Control,
        control: Control,
        is_lit: bool,
        accent: Hsla,
        key: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let faint = theme::selected().blend(accent.opacity(0.2));
        let background = self.shade(control, if is_lit { accent } else { faint }, accent);
        let ink = if is_lit { theme::ink() } else { accent };
        let ink = self.shade(control, ink, theme::ink());
        self.worked(control, Role::Button, cx)
            .h(px(20.0))
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .rounded(theme::SLIGHTLY_ROUND)
            .text_size(theme::LABEL)
            .font_weight(FontWeight::SEMIBOLD)
            .bg(background)
            .text_color(ink)
            .child(control.title())
            .children(key.map(|key| key_hint(key, ink)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    // Not also a press on the row, which a second one would load elsewhere.
                    cx.stop_propagation();
                    view.press(row, cx);
                    view.press(control, cx);
                }),
            )
    }

    /// A line in a list, as wide as the list is.
    pub(crate) fn list_row(
        &self,
        control: Control,
        height: Pixels,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let background = match is_selected {
            true => theme::selected(),
            false => self.shade(control, theme::pane(), theme::row_hovered()),
        };
        self.area(control, cx)
            .role(Role::ListItem)
            .aria_selected(is_selected)
            .h(height)
            .w_full()
            .px(px(theme::INSET))
            .flex()
            .items_center()
            .bg(background)
    }

    /// Something that slides, however it is drawn.
    pub(crate) fn slider_area(&self, control: Control, cx: &mut Context<Self>) -> Stateful<Div> {
        let fraction = control.fraction(&self.snapshot).unwrap_or_default();
        let value = control.value(&self.snapshot);
        self.worked(control, Role::Slider, cx)
            .aria_numeric_value(f64::from(fraction))
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(1.0)
            .when_some(value, |area, value| area.aria_value(value))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                    if control.resting_fraction().is_some() && event.click_count == 2 {
                        view.rest(control, cx);
                    } else {
                        view.grip_slider(control, event.position, cx);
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
        const CAPTION: Pixels = px(14.0);

        let ridden = self.rides.iter().any(|ride| ride.control == control);
        let is_worked = ridden || self.is_held(control) || self.is_pointed(control);
        let in_use = is_worked || self.is_shown_by_mix(control);
        let glow = self.motion.glow(control, Glow::Pointed, in_use);
        let fraction = control.fraction(&self.snapshot).unwrap_or_default();
        let rest = match control.resting_fraction() {
            Some(rest) if rest < 1.0 => rest,
            _ => 0.0,
        };
        let (low, high) = (fraction.min(rest), fraction.max(rest));
        let fill_color = accent.opacity(0.65 + 0.35 * glow);
        let handle_color = theme::handle().blend(theme::bright().opacity(glow));

        let groove = div().absolute().rounded_full().bg(theme::well());
        let fill = div().absolute().bg(fill_color);
        let ink = if glow > 0.5 {
            theme::ink()
        } else {
            theme::text()
        };
        // The key is on the part it moves.
        let key = keys::key_for(control, self.chord).map(|key| key_hint(key, ink));
        let handle = div()
            .absolute()
            .rounded(theme::SLIGHTLY_ROUND)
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
            .text_size(theme::CAPTION)
            .line_height(CAPTION)
            .whitespace_nowrap()
            .map(|caption| match value {
                Some(value) => caption
                    .font(theme::digits())
                    .text_color(theme::text())
                    .child(value),
                None => caption.text_color(theme::muted()).child(label),
            });
        div()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .map(|column| match control.is_horizontal() {
                true => column.w_full(),
                // As wide as any value, so nothing moves when the caption changes.
                false => column.h_full().w(px(36.0)),
            })
            // Clear of the caption, which is as wide as there is room for.
            .children(
                self.mix_ring(control, theme::ROUND)
                    .map(|ring| ring.bottom(CAPTION)),
            )
            .child(track)
            .child(caption.h(CAPTION))
    }
}

/// The height of a `separator`.
pub const SEPARATOR: f32 = 9.0;

/// Between two groups in one list. It stops short of both sides, unlike the line between two panes.
pub fn separator() -> Div {
    div()
        .flex_none()
        .h(px(SEPARATOR))
        .px_2()
        .flex()
        .items_center()
        .child(div().w_full().h(px(theme::HAIRLINE)).bg(theme::handle()))
}

/// Drawn over the edge of what it is put in, without moving anything.
pub fn ring(color: Hsla, corners: Pixels) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(corners)
        .border_2()
        .border_color(color)
}

/// What a menu, or anything else over the panes, is drawn on.
pub fn floating() -> Div {
    div()
        .rounded(theme::ROUND)
        .border_1()
        .border_color(theme::handle())
        .bg(theme::raised())
}

/// The small letter that says which key does this.
pub fn key_hint(key: &'static str, color: Hsla) -> Div {
    let hint = div()
        .text_size(theme::CAPTION)
        .line_height(theme::CAPTION)
        .font_family(theme::CODE_FONT)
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
        // Such a small mark at the top of its line is lost at the usual size.
        "`" => hint
            .text_size(theme::BODY)
            .line_height(theme::BODY)
            .pt(px(6.0))
            .child(key),
        _ => hint.child(key),
    }
}

pub fn icon(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .flex_none()
        .text_color(color)
}

pub fn number(value: impl Into<SharedString>) -> Div {
    div().font(theme::digits()).child(value.into())
}

pub fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0) as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}
