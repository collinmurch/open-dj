use crate::{Control, DeckControl};
use engine::DeckId;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyAction {
    Press(Control),
    /// Bends the speed for as long as the key is down.
    Nudge(DeckId, f64),
    JumpBeats(DeckId, f64),
    Crossfade(f32),
    MoveSelection(isize),
}

const fn press(deck: DeckId, control: DeckControl) -> KeyAction {
    KeyAction::Press(Control::Deck(deck, control))
}

/// Deck A under the left hand, deck B mirrored under the right.
pub const KEYMAP: [(&str, KeyAction); 23] = {
    use DeckControl::*;
    use DeckId::*;
    use KeyAction::*;
    [
        ("1", press(A, Load)),
        ("q", press(A, Cue)),
        ("w", press(A, Play)),
        ("e", press(A, Sync)),
        ("d", press(A, Monitor)),
        ("a", Nudge(A, -0.04)),
        ("s", Nudge(A, 0.04)),
        ("z", JumpBeats(A, -4.0)),
        ("x", JumpBeats(A, 4.0)),
        ("0", press(B, Load)),
        ("p", press(B, Cue)),
        ("o", press(B, Play)),
        ("i", press(B, Sync)),
        ("k", press(B, Monitor)),
        ("l", Nudge(B, -0.04)),
        (";", Nudge(B, 0.04)),
        (".", JumpBeats(B, -4.0)),
        ("/", JumpBeats(B, 4.0)),
        ("c", Crossfade(0.0)),
        ("b", Crossfade(0.5)),
        ("m", Crossfade(1.0)),
        ("up", MoveSelection(-1)),
        ("down", MoveSelection(1)),
    ]
};

pub fn action_for(key: &str) -> Option<KeyAction> {
    let bound = KEYMAP.iter().find(|(name, _)| *name == key);
    bound.map(|(_, action)| *action)
}

/// The key that presses `control`.
pub fn key_for(control: Control) -> Option<&'static str> {
    let bound = |(_, action): &&(_, KeyAction)| *action == KeyAction::Press(control);
    KEYMAP.iter().find(bound).map(|(name, _)| *name)
}
