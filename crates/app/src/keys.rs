use crate::{Control, DeckControl};
use engine::{Band, DeckId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyAction {
    Press(Control),
    /// Bends the speed for as long as the key is down.
    Nudge(DeckId, f64),
    JumpBeats(DeckId, f64),
    /// Puts a slider or a track under the trackpad for as long as the key is down.
    Ride(Control),
    Crossfade(f32),
    MoveSelection(isize),
}

const fn press(deck: DeckId, control: DeckControl) -> KeyAction {
    KeyAction::Press(Control::Deck(deck, control))
}

const fn ride(deck: DeckId, control: DeckControl) -> KeyAction {
    KeyAction::Ride(Control::Deck(deck, control))
}

/// Deck A under the left hand, deck B mirrored under the right.
pub const KEYMAP: [(&str, KeyAction); 38] = {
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
        ("2", ride(A, Waveform)),
        ("3", ride(A, Tempo)),
        ("4", ride(A, Trim)),
        ("r", ride(A, Eq(Band::High))),
        ("f", ride(A, Eq(Band::Mid))),
        ("v", ride(A, Eq(Band::Low))),
        ("t", ride(A, Fader)),
        ("0", press(B, Load)),
        ("p", press(B, Cue)),
        ("o", press(B, Play)),
        ("i", press(B, Sync)),
        ("k", press(B, Monitor)),
        ("l", Nudge(B, -0.04)),
        (";", Nudge(B, 0.04)),
        (".", JumpBeats(B, -4.0)),
        ("/", JumpBeats(B, 4.0)),
        ("9", ride(B, Waveform)),
        ("8", ride(B, Tempo)),
        ("7", ride(B, Trim)),
        ("u", ride(B, Eq(Band::High))),
        ("j", ride(B, Eq(Band::Mid))),
        ("n", ride(B, Eq(Band::Low))),
        ("y", ride(B, Fader)),
        ("space", Ride(Control::Crossfader)),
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

/// The key that presses or rides `control`.
pub fn key_for(control: Control) -> Option<&'static str> {
    key_that(KeyAction::Press(control)).or_else(|| key_that(KeyAction::Ride(control)))
}

pub fn key_that(does: KeyAction) -> Option<&'static str> {
    let bound = KEYMAP.iter().find(|(_, action)| *action == does);
    bound.map(|(name, _)| *name)
}
