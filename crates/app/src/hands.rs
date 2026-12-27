//! What fingers on the trackpad do to whatever has its key held down.

use crate::{Control, DeckControl, DjView, tabs::Tab};
use engine::{DeckCommand, DeckId};
use gpui::{Context, Pixels, Point, ScrollEvent, TouchPhase, point, px};
use std::time::{Duration, Instant};

/// A slider or a track under the trackpad, while its key is down.
#[derive(Clone, Copy, Debug)]
struct Ride {
    control: Control,
    /// Where the fingers have put it, once they move. They can move several times between snapshots.
    fraction: Option<f32>,
    /// Whether this is a track that the fingers have taken hold of.
    pulling: bool,
    /// How far they have gone towards the next length, for a loop.
    toward: f32,
    /// Whether the fingers have moved it at all. If not, its key may only have been tapped.
    moved: bool,
    since: Instant,
}

/// Fingers on the trackpad.
#[derive(Clone, Copy, Debug, Default)]
struct Touch {
    /// How far they have gone without it being clear which way.
    unclear: Point<Pixels>,
    sideways: Option<bool>,
}

impl Touch {
    /// Keeps to the way the fingers first go, so that a crooked slide does one thing.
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

/// The left hand on the keyboard, and the right on the trackpad.
#[derive(Debug, Default)]
pub(crate) struct Hands {
    rides: Vec<Ride>,
    /// The key being held that changes what others do.
    pub(crate) chord: Option<&'static str>,
    /// How far fingers have gone towards the next library row, while they move the selection.
    browsing: Option<Pixels>,
    /// The sliders whose keys have just gone down, and when, until fingers move them.
    tapped: Vec<(Control, Instant)>,
    /// `None` once the fingers leave, though the trackpad goes on reporting movement.
    touch: Option<Touch>,
}

impl Hands {
    pub(crate) fn is_riding(&self, control: Control) -> bool {
        self.rides.iter().any(|ride| ride.control == control)
    }

    /// Something else has put a slider at `fraction`, and fingers on it go on from there.
    pub(crate) fn put(&mut self, control: Control, fraction: f32) {
        let mut rides = self.rides.iter_mut();
        if let Some(ride) = rides.find(|ride| ride.control == control) {
            ride.fraction = Some(fraction);
        }
    }

    /// Whether fingers move the selection.
    pub(crate) fn browse(&mut self, is_browsing: bool) {
        self.browsing = is_browsing.then_some(px(0.0));
    }

    /// How far fingers have moved what is ridden. `None` once they have left.
    fn moved(&mut self, event: &ScrollEvent) -> Option<Point<Pixels>> {
        const FINE: f32 = 0.25;

        let touch = self.touch.as_mut()?;
        let mut moved = event.delta.pixel_delta(px(0.0));
        if self.rides.len() > 1 {
            moved = touch.along_one_axis(moved);
        }
        if event.modifiers.shift {
            moved *= FINE;
        }
        Some(moved)
    }

    /// Whether two decks give each other what is ridden.
    fn is_trading(&self) -> bool {
        matches!(
            self.rides.as_slice(),
            [one, other] if one.control.trades_with(other.control)
        )
    }
}

impl DjView {
    /// Moves whatever is ridden. Returns whether the movement was meant for it.
    pub(crate) fn swiped(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        match event.touch_phase {
            TouchPhase::Started => self.hands.touch = Some(Touch::default()),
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
            for index in 0..self.hands.rides.len() {
                self.move_ride(index, moved, cx);
            }
        }
        true
    }

    fn browse(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        const ROW: f32 = 24.0;

        if let (Some(gone), Some(_)) = (&mut self.hands.browsing, self.hands.touch) {
            *gone += event.delta.pixel_delta(px(0.0)).y;
            let rows = (*gone / px(ROW)).trunc();
            *gone -= px(rows * ROW);
            self.move_selection(rows as isize, cx);
        }
    }

    fn move_ride(&mut self, index: usize, moved: Point<Pixels>, cx: &mut Context<Self>) {
        /// How far fingers move a slider from end to end.
        const TRAVEL: Pixels = px(400.0);

        // Fingers push the page, as macOS does unless told otherwise, so up is negative.
        let (right, up) = (moved.x / TRAVEL, -moved.y / TRAVEL);
        let is_trading = right != 0.0 && self.hands.is_trading();
        let control = self.hands.rides[index].control;
        let distance = match control {
            Control::Crossfader | Control::Deck(_, DeckControl::Waveform) => right,
            // Its buttons are side by side, and more is up everywhere else.
            Control::Deck(_, DeckControl::Loop) => right + up,
            Control::Deck(DeckId::A, _) if is_trading => -right,
            _ if is_trading => right,
            _ => up,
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
            _ => self.move_slider(index, distance, is_trading, cx),
        }
    }

    fn move_slider(
        &mut self,
        index: usize,
        distance: f32,
        is_trading: bool,
        cx: &mut Context<Self>,
    ) {
        let Ride {
            control, fraction, ..
        } = self.hands.rides[index];
        let Some(from) = fraction.or_else(|| control.fraction(&self.snapshot)) else {
            return;
        };
        // A trade gives back what was taken away, and does not boost.
        let most = match control.resting_fraction() {
            Some(rest) if is_trading => from.max(rest),
            _ => 1.0,
        };
        let fraction = (from + distance).clamp(0.0, most);
        self.hands.rides[index].fraction = Some(fraction);
        self.slide(control, fraction, cx);
    }

    fn stretch_loop(&mut self, id: DeckId, index: usize, distance: f32, cx: &mut Context<Self>) {
        /// How many times it doubles from one end of a slider to the other.
        const LENGTHS: f32 = 8.0;

        let toward = self.hands.rides[index].toward + distance * LENGTHS;
        self.hands.rides[index].toward = toward.fract();
        self.resize_loop(id, 2.0f64.powf(toward.trunc().into()), cx);
    }

    /// The waveform goes the way the fingers go. A playing track only bends, as the jog wheel of a
    /// club player does, so that this cannot stop the music.
    fn move_track(&mut self, id: DeckId, index: usize, right: Pixels, cx: &mut Context<Self>) {
        const BEND_PER_PIXEL: f64 = 0.000_25;

        let deck = self.snapshot.deck(id);
        let pulling = self.hands.rides[index].pulling;
        if !pulling && deck.playing && !deck.listening {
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

    /// Lets go of a pulled track, which then plays on if it was playing.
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
            self.hands.rides.remove(index);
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
        });
        self.hands.touch = self.hands.touch.map(|_| Touch::default());
        cx.notify();
    }

    /// Whether this is the second of two quick taps, whatever else is tapped between them.
    pub(crate) fn is_double_tap(&mut self, control: Control, cx: &mut Context<Self>) -> bool {
        const DOUBLE_TAP: Duration = Duration::from_millis(350);

        let now = cx.background_executor().now();
        self.hands.tapped.retain(|(_, at)| now - *at < DOUBLE_TAP);
        let is_second = self
            .hands
            .tapped
            .iter()
            .any(|(tapped, _)| *tapped == control);
        self.hands.tapped.push((control, now));
        is_second
    }

    /// Ends a ride. Returns whether it was only a tap: short, and without moving anything.
    pub(crate) fn end_tap(&mut self, control: Control, cx: &mut Context<Self>) -> bool {
        const TAP: Duration = Duration::from_millis(500);

        let now = cx.background_executor().now();
        let ride = self.hands.rides.iter().find(|ride| ride.control == control);
        let tapped = ride.is_some_and(|ride| !ride.moved && now - ride.since < TAP);
        self.end_ride(control, cx);
        tapped
    }

    pub(crate) fn move_selection(&mut self, rows: isize, cx: &mut Context<Self>) {
        match self.tab() {
            Tab::Mixes => self.mixes.list.move_by(rows),
            Tab::Music | Tab::Performance => self.music.list.move_by(rows),
        }
        cx.notify();
    }

    /// The system does not report keys or buttons released while another window has focus.
    pub(crate) fn take_hands_off(&mut self, cx: &mut Context<Self>) {
        self.let_go(cx);
        self.hands.chord = None;
        self.hands.browsing = None;
        while let Some(ride) = self.hands.rides.last() {
            self.end_ride(ride.control, cx);
        }
        for id in DeckId::ALL {
            self.lift(Control::Deck(id, DeckControl::Cue), cx);
            self.lift(Control::Deck(id, DeckControl::Loop), cx);
        }
    }
}
