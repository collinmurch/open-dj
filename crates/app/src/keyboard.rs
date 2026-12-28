//! Key presses and releases.

use crate::{
    Control, DeckControl, DjView,
    hands::Down,
    keys::{self, KeyAction, OPTION},
};
use engine::{DeckCommand, DeckId};
use gpui::{Context, KeyDownEvent, KeyUpEvent, Window};

const LEAST_JUMP_BEATS: f64 = 4.0;
const ROLL_BEATS: f64 = 0.5;

impl DjView {
    pub(crate) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        if stroke.key == "escape" && self.popup.close() {
            cx.notify();
        }
        if stroke.modifiers.platform || stroke.modifiers.control {
            return;
        }
        let (key, shift) = keys::without_shift(&stroke.key, stroke.modifiers.shift);
        let chord = match stroke.modifiers.alt {
            true => Some(OPTION),
            false => self.hands.chord,
        };
        let Some(mut action) = keys::action_for(key, chord) else {
            return;
        };
        if DeckId::ALL.into_iter().any(|id| self.is_loop_held(id)) {
            action = action.with_loop_held();
        }
        if event.is_held && !matches!(action, KeyAction::MoveSelection(_)) {
            return;
        }
        // Its release may have gone unreported.
        if let Some(down) = self.hands.take_up(key) {
            self.finish(&down, false, cx);
        }
        if keys::chord_of(key).is_some() {
            self.hands.chord = keys::chord_of(key);
        } else {
            // Used with another, it was not tapped.
            self.hands.forget_chord_taps();
        }
        let shift = shift && self.heeds_shift(action);
        let back = self.act(action, shift, cx);
        self.hands.put_down(Down {
            key: key.to_owned(),
            action,
            shift,
            back,
        });
    }

    /// Whether shift changes what a key does. If not, it slows the fingers.
    fn heeds_shift(&self, action: KeyAction) -> bool {
        match action {
            KeyAction::Press(Control::Deck(_, DeckControl::Loop)) | KeyAction::Track(_) => true,
            KeyAction::Ride(control) => self.can_flip(control),
            _ => false,
        }
    }

    /// Does what a key does on its way down. Returns where to put a control when it comes up, if
    /// it is flipped only until then.
    fn act(&mut self, action: KeyAction, shift: bool, cx: &mut Context<Self>) -> Option<f32> {
        match action {
            // Acts at once. While down, fingers and arrow keys resize the loop.
            KeyAction::Press(control @ Control::Deck(id, DeckControl::Loop)) => {
                if shift {
                    self.roll(id, ROLL_BEATS, cx);
                } else {
                    self.press(control, cx);
                }
                self.ride(control, cx);
            }
            KeyAction::Press(control) => self.press(control, cx),
            KeyAction::Ride(control) if shift => {
                return self.flip_for_now(control, cx);
            }
            KeyAction::Ride(control) => {
                self.ride(control, cx);
                if self.is_double_tap(control, cx) {
                    self.flip(control, cx);
                }
            }
            KeyAction::Track(id) => {
                self.ride(Control::Deck(id, DeckControl::Waveform), cx);
            }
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
        None
    }

    pub(crate) fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (key, _) = keys::without_shift(&event.keystroke.key, false);
        if self.hands.chord == Some(key) {
            self.hands.chord = None;
            cx.notify();
        }
        if let Some(down) = self.hands.take_up(key) {
            self.finish(&down, true, cx);
        }
    }

    /// Ends what a key began, whatever else has been pressed or released since.
    pub(crate) fn finish(&mut self, down: &Down, may_be_tap: bool, cx: &mut Context<Self>) {
        match down.action {
            KeyAction::Press(control) => {
                self.end_ride(control, cx);
                self.lift(control, cx);
            }
            KeyAction::Ride(control) => match down.back {
                Some(back) => self.flip_back(control, back, cx),
                None => self.end_ride(control, cx),
            },
            KeyAction::Track(id) => {
                let was_tapped = self.end_tap(Control::Deck(id, DeckControl::Waveform), cx);
                if was_tapped && may_be_tap {
                    let beats = self.loop_beats(id).max(LEAST_JUMP_BEATS);
                    let beats = if down.shift { -beats } else { beats };
                    self.send_deck(id, DeckCommand::JumpBeats(beats), cx);
                }
            }
            KeyAction::Browse => self.hands.browse(false),
            _ => {}
        }
    }
}
