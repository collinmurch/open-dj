//! What the pointer is over, and what the mouse button has taken hold of.

use crate::{Control, DeckControl, DjView, layout::Edge, waveform};
use engine::{DeckCommand, DeckId};
use gpui::{Context, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window, px};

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
        /// How big what it resizes was, and where the pointer was.
        from: f32,
        at: Point<Pixels>,
    },
    Scrollbar {
        /// From the start of its thumb to the pointer.
        offset: f32,
    },
}

/// What is being dragged, which decides where it can go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cargo {
    /// Goes on a deck.
    Music,
    /// Takes over both decks.
    Mix,
}

#[derive(Debug, Default)]
pub(crate) struct Pointer {
    over: Option<Control>,
    /// The row or tab under it, which it still is over a button on that.
    row: Option<Control>,
    grip: Option<Grip>,
    /// What is being dragged over the window.
    cargo: Option<Cargo>,
    /// How far along the overview under it.
    along: f32,
    /// The title bar is held, and moving would take the window along.
    holds_window: bool,
}

impl Pointer {
    /// To be called before drawing, as nothing says that it has left what is no longer there.
    pub(crate) fn begin(&mut self, is_there: impl Fn(Control) -> bool, is_dragging: bool) {
        self.over = self.over.filter(|control| is_there(*control));
        self.row = self.row.filter(|row| is_there(*row));
        self.cargo = self.cargo.filter(|_| is_dragging);
    }

    /// It has come over a control, or left it.
    pub(crate) fn cross(&mut self, control: Control, is_inside: bool) {
        let cross = |place: &mut Option<Control>| {
            if is_inside {
                *place = Some(control);
            } else {
                place.take_if(|place| *place == control);
            }
        };
        if control.has_buttons() {
            cross(&mut self.row);
        }
        cross(&mut self.over);
    }

    pub(crate) fn over(&self) -> Option<Control> {
        self.over
    }

    pub(crate) fn row(&self) -> Option<Control> {
        self.row
    }

    pub(crate) fn grip(&self) -> Option<Grip> {
        self.grip
    }

    pub(crate) fn take(&mut self, grip: Grip) {
        self.grip = Some(grip);
    }

    /// Returns whether it held anything.
    fn let_go(&mut self) -> bool {
        self.grip.take().is_some()
    }

    pub(crate) fn holds(&self, control: Control) -> bool {
        matches!(self.grip, Some(Grip::Button(held) | Grip::Slider { control: held, .. }) if held == control)
    }

    /// Whether it is on a control, and not busy with something else.
    pub(crate) fn is_on(&self, control: Control) -> bool {
        self.over == Some(control) && (self.grip.is_none() || self.holds(control))
    }

    pub(crate) fn cargo(&self) -> Option<Cargo> {
        self.cargo
    }

    /// Returns whether that is news.
    pub(crate) fn carry(&mut self, cargo: Cargo) -> bool {
        self.cargo.replace(cargo) != Some(cargo)
    }

    /// Returns whether it was held.
    pub(crate) fn hold_window(&mut self, is_held: bool) -> bool {
        std::mem::replace(&mut self.holds_window, is_held)
    }
}

impl DjView {
    pub(crate) fn grip_waveform(&mut self, id: DeckId, pointer: Point<Pixels>) {
        self.pointer.take(Grip::Waveform {
            id,
            at: pointer.x,
            moving: false,
        });
    }

    pub(crate) fn seconds_per_pixel(&self, id: DeckId) -> f64 {
        waveform::visible_seconds(self.snapshot.deck(id)) / f64::from(self.arrangement.width())
    }

    pub(crate) fn mouse_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        const CLICK_SLOP: Pixels = px(3.0);
        if self.pointer.grip.is_some() && event.pressed_button != Some(MouseButton::Left) {
            self.let_go(cx);
        }
        match self.pointer.grip {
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
                self.pointer.take(Grip::Waveform {
                    id,
                    at: event.position.x,
                    moving: true,
                });
            }
            Some(Grip::Edge { edge, from, at }) => {
                self.pull_edge(edge, from, event.position - at, cx);
            }
            Some(Grip::Scrollbar { offset }) => self.drag_scrollbar(offset, event.position, cx),
            Some(Grip::Button(_)) | None => {}
        }
    }

    pub(crate) fn mouse_released(
        &mut self,
        event: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer.hold_window(false);
        if let Some(Grip::Waveform {
            id, moving: false, ..
        }) = self.pointer.grip
            && let Some(bounds) = self.bounds_of(Control::Deck(id, DeckControl::Waveform))
        {
            let ahead = f64::from(event.position.x - bounds.center().x);
            let target = self.snapshot.deck(id).position + ahead * self.seconds_per_pixel(id);
            self.send_deck(id, DeckCommand::SeekSeconds(target), cx);
        }
        self.let_go(cx);
    }

    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        match self.pointer.grip {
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
        if self.pointer.let_go() {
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
            self.pointer.along = along.clamp(0.0, 1.0);
            cx.notify();
        }
    }

    /// The time in the track under the pointer, while it is over a deck's overview.
    pub(crate) fn pointed_time(&self, id: DeckId) -> Option<f64> {
        let overview = Control::Deck(id, DeckControl::Overview);
        let deck = self.snapshot.deck(id);
        if self.pointer.over != Some(overview)
            || self.pointer.grip.is_some()
            || deck.track.is_none()
        {
            return None;
        }
        Some(f64::from(self.pointer.along) * deck.duration)
    }
}
