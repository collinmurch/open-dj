//! The parts that everything is built from, one of each kind.

use crate::{
    Control, DeckControl, DjView,
    keys::{self, Shortcut},
    motion::{Glow, PATIENCE},
    pointer::Grip,
    theme,
};
use gpui::{
    AnyView, App, Context, Div, FontWeight, Hsla, MouseButton, Pixels, Role, SharedString,
    Stateful, Svg, Toggled, Window, canvas, div, prelude::*, px, svg,
};

pub enum Face {
    Text(SharedString),
    Icon(&'static str),
    /// Both, for controls with more state than on or off.
    Both(&'static str, SharedString),
}

/// A control's name, and how to use it from the keyboard.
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
    /// An element for `control` that records where it is drawn.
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

    /// A `place` that also knows when it is pointed at, and opens its menu.
    pub(crate) fn area(&self, control: Control, cx: &mut Context<Self>) -> Stateful<Div> {
        self.place(control)
            .on_hover(cx.listener(move |view, inside, _, cx| {
                view.pointer.cross(control, *inside);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, event, _, cx| view.right_click(control, event, cx)),
            )
    }

    /// An `area` that can be used, with a tooltip and a name for screen readers.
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
                area.aria_keyshortcuts(key.spoken())
            })
            .tooltip(move |_: &mut Window, cx: &mut App| -> AnyView {
                cx.new(|_| Tip(control)).into()
            })
            .tooltip_show_delay(PATIENCE)
    }

    /// `plain`, or `pointed` while the pointer is on it.
    pub(crate) fn shade(&self, control: Control, plain: Hsla, pointed: Hsla) -> Hsla {
        let glow = Glow::Pointed;
        let glow = self.motion.glow(control, glow, self.pointer.is_on(control));
        plain.blend(pointed.opacity(glow))
    }

    /// Around whatever the mix is moving.
    pub(crate) fn mix_ring(&self, control: Control, corners: Pixels) -> Option<Div> {
        let is_shown = self.is_shown_by_mix(control);
        let glow = self.motion.glow(control, Glow::Performed, is_shown);
        (glow > 0.0).then(|| ring(theme::text().opacity(glow), corners))
    }

    /// Acts on press, not release: timing matters on a deck.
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
            .glow(control, Glow::Pressed, self.pointer.holds(control));
        let background = self
            .shade(control, plain, pointed)
            .blend(theme::bright().opacity(0.3 * pressed));
        let hint = keys::key_for(control, self.hands.chord).map(|key| {
            key_hint(key, ink.opacity(0.7))
                .absolute()
                // Clear of the label, however narrow the button.
                .top(px(1.0))
                .right(px(4.0))
        });
        let word = |label: SharedString| {
            div()
                .min_w_0()
                .text_size(theme::LABEL)
                // Two words on a narrow button take two lines.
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
                    view.pointer.take(Grip::Button(control));
                    view.press(control, cx);
                }),
            )
    }

    /// A button in the title bar, or floating. Acts on release, like the system's.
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
            // Do not press what is underneath too.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }

    /// Whether a row shows its buttons: the one pointed at, or else the one selected. While a row's menu is open,
    /// none does, since the menu offers the same.
    pub(crate) fn is_row_in_hand(&self, row: Control, is_selected: bool) -> bool {
        if let Some(Control::Row(_) | Control::Mix(_)) = self.popup.of() {
            return false;
        }
        match self.pointer.row() {
            // A tab is not in the list.
            Some(Control::Tab(_)) | None => is_selected,
            Some(pointed) => pointed == row,
        }
    }

    /// A small button on a row, which it selects first. `key` works it too.
    pub(crate) fn row_button(
        &self,
        row: Control,
        control: Control,
        is_lit: bool,
        accent: Hsla,
        key: Option<Shortcut>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let faint = theme::selected().blend(accent.opacity(0.2));
        let background = self.shade(control, if is_lit { accent } else { faint }, accent);
        let ink = if is_lit { theme::ink() } else { accent };
        let ink = self.shade(control, ink, theme::ink());
        let (mark, title) = match control {
            Control::Deck(id, DeckControl::Load) => (Some("record"), ["A", "B"][id as usize]),
            _ => (None, control.title()),
        };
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
            .children(mark.map(|mark| icon(mark, 12.0, ink)))
            .child(title)
            .children(key.map(|key| key_hint(key, ink)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    // Not a press on the row too: a second one would load it elsewhere.
                    cx.stop_propagation();
                    view.press(row, cx);
                    view.press(control, cx);
                }),
            )
    }

    /// A row in a list, as wide as the list.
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
}

/// Between groups in a list. Stops short of both sides, unlike the line between panes.
pub fn separator() -> Div {
    div()
        .flex_none()
        .h(px(theme::SEPARATOR))
        .px_2()
        .flex()
        .items_center()
        .child(div().w_full().h(px(theme::HAIRLINE)).bg(theme::handle()))
}

/// Drawn over the edge of its parent, without moving anything.
pub fn ring(color: Hsla, corners: Pixels) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(corners)
        .border_2()
        .border_color(color)
}

/// The background of a menu, or anything else over the panes.
pub fn floating() -> Div {
    div()
        .rounded(theme::ROUND)
        .border_1()
        .border_color(theme::handle())
        .bg(theme::raised())
}

pub fn key_hint(shortcut: Shortcut, color: Hsla) -> Div {
    let hint = div()
        .text_size(theme::CAPTION)
        .line_height(theme::CAPTION)
        .font_family(theme::CODE_FONT)
        .text_color(color);
    match shortcut.key {
        // Drawn as on a keyboard, since the word would not fit.
        "space" => hint
            .w(px(8.0))
            .h(px(4.0))
            .border_color(color)
            .border_l_1()
            .border_r_1()
            .border_b_1(),
        // This mark is too small at the usual size.
        "`" => hint
            .text_size(theme::BODY)
            .line_height(theme::BODY)
            .pt(px(6.0))
            .child("`"),
        _ => hint.child(shortcut.label()),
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
