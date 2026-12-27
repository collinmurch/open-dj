//! Everything that slides: how it is drawn, taken hold of and moved.

use crate::{
    Control, DeckControl, DjView, keys, motion::Glow, pointer::Grip, theme, widgets::key_hint,
};
use engine::{DeckCommand, Pace};
use gpui::{
    Bounds, Context, Div, Hsla, MouseButton, MouseDownEvent, Pixels, Point, Role, Stateful, div,
    point, prelude::*, px, relative,
};
use std::ops::Range;

/// How long a slider's handle is, along its slider.
pub const HANDLE: f32 = 14.0;

/// What a slider's handle goes along, filled from where it rests to where it is.
struct Track {
    is_across: bool,
    fraction: f32,
    filled: Range<f32>,
    fill: Hsla,
    handle: Hsla,
    key: Option<&'static str>,
    ink: Hsla,
}

impl Track {
    fn draw(self, area: Stateful<Div>) -> Stateful<Div> {
        const GROOVE: f32 = 4.0;
        const BREADTH: f32 = 24.0;

        let inset = px((BREADTH - GROOVE) / 2.0);
        let half = px(HANDLE / 2.0);
        let (start, length) = (
            relative(self.filled.start),
            relative(self.filled.end - self.filled.start),
        );
        let travel = div().absolute();
        let groove = div().absolute().rounded_full().bg(theme::well());
        let fill = div().absolute().bg(self.fill);
        let handle = div()
            .absolute()
            .rounded(theme::SLIGHTLY_ROUND)
            .bg(self.handle)
            .flex()
            .items_center()
            .justify_center()
            // The key is on the part it moves.
            .children(self.key.map(|key| key_hint(key, self.ink)));
        let (area, travel, groove, fill, handle) = if self.is_across {
            (
                area.w_full().h(px(BREADTH)),
                travel.left(half).right(half).h_full(),
                groove.top(inset).h(px(GROOVE)).w_full(),
                fill.top(inset).h(px(GROOVE)).left(start).w(length),
                handle
                    .left(relative(self.fraction))
                    .ml(-half)
                    .w(px(HANDLE))
                    .h_full(),
            )
        } else {
            (
                area.w(px(BREADTH)).flex_1(),
                travel.top(half).bottom(half).w_full(),
                groove.left(inset).w(px(GROOVE)).h_full(),
                fill.left(inset).w(px(GROOVE)).bottom(start).h(length),
                handle
                    .top(relative(1.0 - self.fraction))
                    .mt(-half)
                    .h(px(HANDLE))
                    .w_full(),
            )
        };
        area.child(travel.child(groove).child(fill).child(handle))
    }
}

impl DjView {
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
            self.memory.headphone_volume = fraction.clamp(0.0, 1.0);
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
    pub(crate) fn fraction_at(
        &self,
        control: Control,
        pointer: Point<Pixels>,
    ) -> Option<(f32, Pixels)> {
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
        self.pointer.take(Grip::Slider { control, offset });
        if !on_handle {
            self.slide(control, along, cx);
        }
        cx.notify();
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
        const CAPTION: Pixels = px(14.0);

        let is_held = self.hands.is_riding(control) || self.pointer.holds(control);
        let is_worked = is_held || self.pointer.is_on(control);
        let in_use = is_worked || self.is_shown_by_mix(control);
        let glow = self.motion.glow(control, Glow::Pointed, in_use);
        let fraction = control.fraction(&self.snapshot).unwrap_or_default();
        let rest = match control.resting_fraction() {
            Some(rest) if rest < 1.0 => rest,
            _ => 0.0,
        };
        let area = self.slider_area(control, cx);
        let track = Track {
            is_across: control.is_horizontal(),
            fraction,
            filled: fraction.min(rest)..fraction.max(rest),
            fill: accent.opacity(0.65 + 0.35 * glow),
            handle: theme::handle().blend(theme::bright().opacity(glow)),
            key: keys::key_for(control, self.hands.chord),
            ink: if glow > 0.5 {
                theme::ink()
            } else {
                theme::text()
            },
        }
        .draw(area);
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
