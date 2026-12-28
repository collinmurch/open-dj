//! What both hands hold: the left on the keyboard, and the right on the trackpad.

mod flips;
mod riding;

use crate::{Control, DjView, keys::KeyAction, tabs::Tab};
use engine::DeckId;
use flips::Flips;
use gpui::{Context, Pixels, ScrollEvent, px};
use riding::{Ride, Touch};
use std::time::{Duration, Instant};

/// A key that is down. What it began, it ends, so nothing pressed or released since matters.
#[derive(Clone, Debug)]
pub(crate) struct Down {
    pub(crate) key: String,
    pub(crate) action: KeyAction,
    /// Whether shift went down first, and does something to this key.
    pub(crate) shift: bool,
    /// Where to put a control that is flipped until then.
    pub(crate) back: Option<f32>,
}

#[derive(Debug, Default)]
pub(crate) struct Hands {
    rides: Vec<Ride>,
    downs: Vec<Down>,
    /// The held key that changes what others do.
    pub(crate) chord: Option<&'static str>,
    /// Progress towards the next library row, while moving the selection.
    browsing: Option<Pixels>,
    /// Sliders whose keys have just gone down, and when, until fingers move them.
    tapped: Vec<(Control, Instant)>,
    flips: Flips,
    /// `None` once the fingers leave, though the trackpad keeps reporting movement.
    touch: Option<Touch>,
}

impl Hands {
    pub(crate) fn is_riding(&self, control: Control) -> bool {
        self.rides.iter().any(|ride| ride.control == control)
    }

    /// Something else has put a slider at `fraction`, so fingers continue from there.
    pub(crate) fn put(&mut self, control: Control, fraction: f32) {
        let mut rides = self.rides.iter_mut();
        if let Some(ride) = rides.find(|ride| ride.control == control) {
            ride.fraction = Some(fraction);
        }
    }

    /// Sets whether fingers move the selection.
    pub(crate) fn browse(&mut self, is_browsing: bool) {
        self.browsing = is_browsing.then_some(px(0.0));
    }

    pub(crate) fn put_down(&mut self, down: Down) {
        self.downs.push(down);
    }

    pub(crate) fn take_up(&mut self, key: &str) -> Option<Down> {
        let index = self.downs.iter().position(|down| down.key == key)?;
        Some(self.downs.remove(index))
    }

    /// Whether shift is held for what it does to another key, and so not to slow the fingers.
    fn has_shifted_key(&self) -> bool {
        self.downs.iter().any(|down| down.shift)
    }

    fn is_scratching(&self, id: DeckId) -> bool {
        let mut downs = self.downs.iter();
        downs.any(|down| down.shift && down.action == KeyAction::Track(id))
    }

    /// Those not on a deck have keys that others are used with.
    pub(crate) fn forget_chord_taps(&mut self) {
        self.tapped
            .retain(|(control, _)| matches!(control, Control::Deck(..)));
    }
}

impl DjView {
    fn browse(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        const ROW: f32 = 24.0;

        if let (Some(gone), Some(_)) = (&mut self.hands.browsing, self.hands.touch) {
            *gone += event.delta.pixel_delta(px(0.0)).y;
            let rows = (*gone / px(ROW)).trunc();
            *gone -= px(rows * ROW);
            self.move_selection(rows as isize, cx);
        }
    }

    /// Whether this is the second of two quick taps. Others may be tapped between them.
    pub(crate) fn is_double_tap(&mut self, control: Control, cx: &mut Context<Self>) -> bool {
        const DOUBLE_TAP: Duration = Duration::from_millis(350);

        let now = cx.background_executor().now();
        self.hands.tapped.retain(|(_, at)| now - *at < DOUBLE_TAP);
        let is_second = self
            .hands
            .tapped
            .iter()
            .any(|(tapped, _)| *tapped == control);
        if is_second {
            // A third tap is the first of another two.
            self.hands.tapped.retain(|(tapped, _)| *tapped != control);
        } else {
            self.hands.tapped.push((control, now));
        }
        is_second
    }

    pub(crate) fn move_selection(&mut self, rows: isize, cx: &mut Context<Self>) {
        match self.tab() {
            Tab::Mixes => self.mixes.list.move_by(rows),
            Tab::Music | Tab::Performance => self.music.list.move_by(rows),
        }
        cx.notify();
    }

    /// macOS does not report keys or buttons released while another window has focus.
    pub(crate) fn take_hands_off(&mut self, cx: &mut Context<Self>) {
        self.let_go(cx);
        self.hands.chord = None;
        for down in std::mem::take(&mut self.hands.downs) {
            self.finish(&down, false, cx);
        }
    }
}
