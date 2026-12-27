//! What keys do as they go down and come up.

use crate::{
    Control, DeckControl, DjView,
    keys::{self, KeyAction},
};
use engine::{DeckCommand, DeckId};
use gpui::{Context, KeyDownEvent, KeyUpEvent, Window};

const JUMP_BEATS: f64 = 4.0;
const ROLL_BEATS: f64 = 0.5;

impl DjView {
    pub(crate) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        if stroke.key == "escape" && self.outputs.close_menu() {
            cx.notify();
        }
        if stroke.modifiers.platform || stroke.modifiers.control {
            return;
        }
        let (key, shift) = keys::without_shift(&stroke.key, stroke.modifiers.shift);
        let Some(mut action) = keys::action_for(key, self.hands.chord) else {
            return;
        };
        if DeckId::ALL.into_iter().any(|id| self.is_loop_held(id)) {
            action = action.with_loop_held();
        }
        if stroke.modifiers.alt && !action.heeds_option() {
            return;
        }
        if event.is_held && !matches!(action, KeyAction::MoveSelection(_)) {
            return;
        }
        self.hands.chord = keys::chord_of(key).or(self.hands.chord);
        match action {
            // It acts at once, unless option says not to. While it is down, fingers and arrows make it
            // longer or shorter.
            KeyAction::Press(control @ Control::Deck(id, DeckControl::Loop)) => {
                if shift {
                    self.roll(id, ROLL_BEATS, cx);
                } else if !stroke.modifiers.alt {
                    self.press(control, cx);
                }
                self.ride(control, cx);
            }
            KeyAction::Press(control) => self.press(control, cx),
            KeyAction::Ride(control) => {
                self.ride(control, cx);
                if self.is_double_tap(control, cx) {
                    self.rest(control, cx);
                }
            }
            KeyAction::PressOrRide(_, control) => self.ride(control, cx),
            KeyAction::Track(id) => self.ride(Control::Deck(id, DeckControl::Waveform), cx),
            KeyAction::Browse => self.hands.browse(true),
            KeyAction::Crossfade(position) => {
                self.slide(Control::Crossfader, position, cx);
                self.hands.put(Control::Crossfader, position);
            }
            KeyAction::MoveSelection(rows) => self.move_selection(rows, cx),
            KeyAction::ResizeLoops(times) => {
                for id in DeckId::ALL {
                    if self.is_loop_held(id) {
                        self.resize_loop(id, times, cx);
                    }
                }
            }
        }
    }

    pub(crate) fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let (key, shift) = keys::without_shift(&stroke.key, stroke.modifiers.shift);
        if self.hands.chord == Some(key) {
            self.hands.chord = None;
            cx.notify();
        }
        // Whatever the key did as it went down, only these need ending.
        match keys::action_for(key, None) {
            Some(KeyAction::Press(control)) => {
                self.end_ride(control, cx);
                self.lift(control, cx);
            }
            Some(KeyAction::Ride(control)) => self.end_ride(control, cx),
            Some(KeyAction::PressOrRide(pressed, ridden)) => {
                match (self.end_tap(ridden, cx), shift) {
                    (true, true) => self.rest(ridden, cx),
                    (true, false) => self.press(pressed, cx),
                    (false, _) => {}
                }
            }
            Some(KeyAction::Track(id)) => {
                if self.end_tap(Control::Deck(id, DeckControl::Waveform), cx) {
                    let beats = if shift { -JUMP_BEATS } else { JUMP_BEATS };
                    self.send_deck(id, DeckCommand::JumpBeats(beats), cx);
                }
            }
            Some(KeyAction::Browse) => self.hands.browse(false),
            _ => {}
        }
    }
}
