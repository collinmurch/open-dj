//! Rides: controls that follow fingers on the trackpad while their keys are held.

use super::Hands;
use crate::{Control, DeckControl, DjView, keys};
use engine::{DeckCommand, DeckId};
use gpui::{Context, Pixels, Point, ScrollEvent, TouchPhase, point, px};
use std::time::{Duration, Instant};

/// A slider or a track under the trackpad, while its key is down.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ride {
    pub(super) control: Control,
    /// Where the fingers have put it, once they move. They can move several times between
    /// snapshots.
    pub(super) fraction: Option<f32>,
    /// Whether this is a track being pulled.
    pulling: bool,
    /// For a loop, progress towards the next length.
    toward: f32,
    /// Whether the fingers have moved it. If not, the key may only have been tapped.
    moved: bool,
    since: Instant,
    /// Whether a filter has stopped in the middle, where it stays until fingers touch again.
    is_stopped: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Touch {
    /// Movement so far, while its direction is unclear.
    unclear: Point<Pixels>,
    sideways: Option<bool>,
}

impl Touch {
    /// Keeps to the first direction, so that a crooked slide does one thing.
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

impl Hands {
    /// How far to move what is ridden. `None` once the fingers have left.
    fn moved(&mut self, event: &ScrollEvent) -> Option<Point<Pixels>> {
        let touch = self.touch.as_mut()?;
        let mut moved = event.delta.pixel_delta(px(0.0));
        if self.rides.len() > 1 {
            moved = touch.along_one_axis(moved);
        }
        Some(moved)
    }

    /// The deck sliders among what is ridden.
    fn sliders(&self) -> impl Iterator<Item = Control> {
        let controls = self.rides.iter().map(|ride| ride.control);
        controls.filter(|control| is_deck_slider(*control))
    }

    /// Whether a slider rises as fingers go right, while others held with it fall. Those of deck B
    /// do, or on one deck, the one whose key is furthest right. `None` if it is held alone.
    fn rises(&self, control: Control) -> Option<bool> {
        if !is_deck_slider(control) || self.sliders().count() < 2 {
            return None;
        }
        let is_on_b = |control| matches!(control, Control::Deck(DeckId::B, _));
        let is_blend = self
            .sliders()
            .any(|other| is_on_b(other) != is_on_b(control));
        Some(if is_blend {
            is_on_b(control)
        } else {
            self.sliders()
                .all(|other| keys::across(other) <= keys::across(control))
        })
    }
}

impl DjView {
    /// Moves whatever is ridden. Returns whether the movement was meant for it.
    pub(crate) fn swiped(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        const FINE: f32 = 0.25;

        match event.touch_phase {
            TouchPhase::Started => {
                self.hands.touch = Some(Touch::default());
                for ride in &mut self.hands.rides {
                    ride.is_stopped = false;
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.hands.touch = None;
                for index in 0..self.hands.rides.len() {
                    self.stop_pulling(index, cx);
                }
            }
            TouchPhase::Moved => {}
        }
        if self.hands.browsing.is_some() {
            self.browse(event, cx);
            return true;
        }
        if self.hands.rides.is_empty() {
            return false;
        }
        if let Some(moved) = self.hands.moved(event) {
            let is_fine = event.modifiers.shift && !self.hands.has_shifted_key();
            let moved = if is_fine { moved * FINE } else { moved };
            for index in 0..self.hands.rides.len() {
                self.move_ride(index, moved, cx);
            }
        }
        true
    }

    fn move_ride(&mut self, index: usize, moved: Point<Pixels>, cx: &mut Context<Self>) {
        /// Finger travel for a slider's full range.
        const TRAVEL: Pixels = px(400.0);

        // Fingers push the page, as macOS does by default, so up is negative.
        let (right, up) = (moved.x / TRAVEL, -moved.y / TRAVEL);
        let control = self.hands.rides[index].control;
        let rises = self.hands.rises(control).filter(|_| right != 0.0);
        let distance = match control {
            Control::Crossfader | Control::Deck(_, DeckControl::Waveform) => right,
            // Its buttons are side by side, and up means more everywhere else, but belongs to a
            // slider held with it.
            Control::Deck(_, DeckControl::Loop) if self.hands.sliders().next().is_some() => right,
            Control::Deck(_, DeckControl::Loop) => right + up,
            _ => match rises {
                Some(true) => right,
                Some(false) => -right,
                None => up,
            },
        };
        if distance == 0.0 {
            return;
        }
        self.hands.tapped.retain(|(tapped, _)| *tapped != control);
        self.hands.rides[index].moved = true;
        match control {
            Control::Deck(id, DeckControl::Waveform) => self.move_track(id, index, moved.x, cx),
            Control::Deck(id, DeckControl::Loop) => self.stretch_loop(id, index, distance, cx),
            // Its tempo comes from the other deck, which is moving too.
            Control::Deck(id, DeckControl::Tempo)
                if self.snapshot.deck(id).synced
                    && self
                        .hands
                        .is_riding(Control::Deck(id.other(), DeckControl::Tempo)) => {}
            _ => self.move_slider(index, distance, rises.is_some(), cx),
        }
    }

    fn move_slider(&mut self, index: usize, distance: f32, is_apart: bool, cx: &mut Context<Self>) {
        let is_held_with_others = self.hands.rides.len() > 1;
        let Ride {
            control,
            fraction,
            is_stopped,
            ..
        } = self.hands.rides[index];
        if is_stopped {
            return;
        }
        let Some(from) = fraction.or_else(|| control.fraction(&self.snapshot)) else {
            return;
        };
        // Moving levels apart gives back what was taken away, without boosting.
        let is_level = matches!(
            control,
            Control::Deck(
                _,
                DeckControl::Eq(_) | DeckControl::Fader | DeckControl::Trim
            )
        );
        let most = match control.resting_fraction() {
            Some(rest) if is_apart && is_level => from.max(rest),
            _ => 1.0,
        };
        let mut fraction = (from + distance).clamp(0.0, most);
        // As a filter opens, others go on moving. It would go past open, and close the other way.
        if let Control::Deck(_, DeckControl::Filter) = control
            && let Some(rest) = control.resting_fraction()
            && is_held_with_others
            && (from - rest) * (fraction - rest) < 0.0
        {
            fraction = rest;
            self.hands.rides[index].is_stopped = true;
        }
        self.hands.rides[index].fraction = Some(fraction);
        self.slide(control, fraction, cx);
    }

    fn stretch_loop(&mut self, id: DeckId, index: usize, distance: f32, cx: &mut Context<Self>) {
        /// Doublings over a slider's full range.
        const LENGTHS: f32 = 8.0;

        let toward = self.hands.rides[index].toward + distance * LENGTHS;
        self.hands.rides[index].toward = toward.fract();
        self.resize_loop(id, 2.0f64.powf(toward.trunc().into()), cx);
    }

    /// The waveform follows the fingers. A playing track only bends, like a club player's jog
    /// wheel, so this cannot stop the music, unless it is being scratched.
    fn move_track(&mut self, id: DeckId, index: usize, right: Pixels, cx: &mut Context<Self>) {
        const BEND_PER_PIXEL: f64 = 0.000_25;

        let deck = self.snapshot.deck(id);
        let pulling = self.hands.rides[index].pulling;
        if !pulling && !self.hands.is_scratching(id) && deck.playing && !deck.listening {
            let seconds = -f64::from(right) * BEND_PER_PIXEL;
            self.send_deck(id, DeckCommand::Bend(seconds), cx);
            return;
        }
        if !pulling {
            self.hands.rides[index].pulling = true;
            self.send_deck(id, DeckCommand::Grab, cx);
        }
        let seconds = -f64::from(right) * self.seconds_per_pixel(id);
        self.send_deck(id, DeckCommand::Drag(seconds), cx);
    }

    /// Lets go of a pulled track, which resumes if it was playing.
    fn stop_pulling(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Control::Deck(id, _) = self.hands.rides[index].control
            && std::mem::take(&mut self.hands.rides[index].pulling)
        {
            self.send_deck(id, DeckCommand::Release, cx);
        }
    }

    pub(crate) fn end_ride(&mut self, control: Control, cx: &mut Context<Self>) {
        if let Some(index) = self
            .hands
            .rides
            .iter()
            .position(|ride| ride.control == control)
        {
            self.stop_pulling(index, cx);
            let ride = self.hands.rides.remove(index);
            if let Some(fraction) = control.fraction(&self.snapshot).filter(|_| ride.moved) {
                self.hands.flips.leave(control, fraction);
            }
            cx.notify();
        }
    }

    /// Puts a control under the trackpad.
    pub(crate) fn ride(&mut self, control: Control, cx: &mut Context<Self>) {
        self.end_ride(control, cx);
        self.hands.rides.push(Ride {
            control,
            fraction: None,
            pulling: false,
            toward: 0.0,
            moved: false,
            since: cx.background_executor().now(),
            is_stopped: false,
        });
        self.hands.touch = self.hands.touch.map(|_| Touch::default());
        cx.notify();
    }

    /// Ends a ride. Returns whether it was only a tap: short, without moving anything.
    pub(crate) fn end_tap(&mut self, control: Control, cx: &mut Context<Self>) -> bool {
        const TAP: Duration = Duration::from_millis(500);

        let now = cx.background_executor().now();
        let ride = self.hands.rides.iter().find(|ride| ride.control == control);
        let tapped = ride.is_some_and(|ride| !ride.moved && now - ride.since < TAP);
        self.end_ride(control, cx);
        tapped
    }
}

fn is_deck_slider(control: Control) -> bool {
    matches!(control, Control::Deck(..)) && control.resting_fraction().is_some()
}
