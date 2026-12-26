use crate::{Control, DeckControl};
use engine::{Band, DeckId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyAction {
    /// Acts as the key goes down, for what must be in time.
    Press(Control),
    /// Puts a slider under the trackpad for as long as the key is down.
    Ride(Control),
    /// Tapped, presses the first. Held, rides the second.
    PressOrRide(Control, Control),
    /// Tapped, jumps by beats. Held, moves the track under the trackpad.
    Track(DeckId),
    /// Moves through the library with the trackpad for as long as the key is down.
    Browse,
    Crossfade(f32),
    MoveSelection(isize),
    /// Makes the loops that are held so many times as long.
    ResizeLoops(f64),
}

impl KeyAction {
    /// What it is while a loop is held: up is longer, as it is more everywhere else.
    pub fn with_loop_held(self) -> Self {
        match self {
            Self::MoveSelection(rows) => Self::ResizeLoops(if rows < 0 { 2.0 } else { 0.5 }),
            other => other,
        }
    }

    /// Whether option, which otherwise is not for the app, says how to do it.
    pub fn heeds_option(self) -> bool {
        matches!(
            self,
            Self::Press(Control::Deck(_, DeckControl::Loop)) | Self::ResizeLoops(_)
        )
    }
}

const fn press(deck: DeckId, control: DeckControl) -> KeyAction {
    KeyAction::Press(Control::Deck(deck, control))
}

const fn ride(deck: DeckId, control: DeckControl) -> KeyAction {
    KeyAction::Ride(Control::Deck(deck, control))
}

const fn press_or_ride(deck: DeckId, press: DeckControl, ride: DeckControl) -> KeyAction {
    KeyAction::PressOrRide(Control::Deck(deck, press), Control::Deck(deck, ride))
}

/// All under the left hand, as the right is on the trackpad. Deck A has the top two rows and deck B
/// the bottom two, with the sliders in the middle so that each is next to its twin.
pub const KEYMAP: [(&str, KeyAction); 33] = {
    use DeckControl::*;
    use DeckId::*;
    use KeyAction::*;
    [
        ("1", press(A, Cue)),
        ("2", press(A, Play)),
        ("3", press_or_ride(A, Sync, Tempo)),
        ("4", press_or_ride(A, Monitor, Trim)),
        ("5", Track(A)),
        ("6", press(A, Loop)),
        ("7", ride(A, Key)),
        ("q", ride(A, Eq(Band::High))),
        ("w", ride(A, Eq(Band::Mid))),
        ("e", ride(A, Eq(Band::Low))),
        ("r", ride(A, Fader)),
        ("t", ride(A, Filter)),
        ("y", ride(A, Echo)),
        ("a", ride(B, Eq(Band::High))),
        ("s", ride(B, Eq(Band::Mid))),
        ("d", ride(B, Eq(Band::Low))),
        ("f", ride(B, Fader)),
        ("g", ride(B, Filter)),
        ("h", ride(B, Echo)),
        ("z", press(B, Cue)),
        ("x", press(B, Play)),
        ("c", press_or_ride(B, Sync, Tempo)),
        ("v", press_or_ride(B, Monitor, Trim)),
        ("b", Track(B)),
        ("n", press(B, Loop)),
        ("m", ride(B, Key)),
        ("space", Ride(Control::Crossfader)),
        ("`", Ride(Control::HeadphoneMix)),
        ("tab", Browse),
        ("up", MoveSelection(-1)),
        ("down", MoveSelection(1)),
        ("left", ResizeLoops(0.5)),
        ("right", ResizeLoops(2.0)),
    ]
};

/// What the second key does while the first is held.
pub const CHORDS: [(&str, &str, KeyAction); 4] = {
    use DeckControl::Load;
    use DeckId::*;
    use KeyAction::Crossfade;
    [
        ("tab", "q", press(A, Load)),
        ("tab", "a", press(B, Load)),
        ("space", "q", Crossfade(0.0)),
        ("space", "a", Crossfade(1.0)),
    ]
};

/// The key itself, and whether shift is held. macOS reports a shifted digit as its symbol.
pub fn without_shift(key: &str, shift: bool) -> (&str, bool) {
    match key {
        "~" => ("`", true),
        "!" => ("1", true),
        "@" => ("2", true),
        "#" => ("3", true),
        "$" => ("4", true),
        "%" => ("5", true),
        "^" => ("6", true),
        "&" => ("7", true),
        _ => (key, shift),
    }
}

/// `key`, if holding it changes what others do.
pub fn chord_of(key: &str) -> Option<&'static str> {
    let chord = CHORDS.iter().find(|(held, ..)| *held == key);
    chord.map(|(held, ..)| *held)
}

pub fn action_for(key: &str, chord: Option<&str>) -> Option<KeyAction> {
    let chorded = CHORDS
        .iter()
        .find(|(held, second, _)| Some(*held) == chord && *second == key)
        .map(|(.., action)| *action);
    let alone = || KEYMAP.iter().find(|(name, _)| *name == key);
    chorded.or_else(|| alone().map(|(_, action)| *action))
}

/// The key that works `control` just now.
pub fn key_for(control: Control, chord: Option<&str>) -> Option<&'static str> {
    key_that(chord, |action| match action {
        KeyAction::Press(pressed) => pressed == control,
        KeyAction::Ride(ridden) => ridden == control,
        KeyAction::PressOrRide(pressed, ridden) => pressed == control || ridden == control,
        KeyAction::Track(id) => control == Control::Deck(id, DeckControl::Waveform),
        _ => false,
    })
}

/// The key whose action `is` the one wanted, alone or while `chord` is held.
pub fn key_that(chord: Option<&str>, is: impl Fn(KeyAction) -> bool) -> Option<&'static str> {
    let alone = KEYMAP.iter().map(|(key, action)| (*key, *action));
    let chorded = CHORDS
        .iter()
        .filter(|(held, ..)| Some(*held) == chord)
        .map(|(_, key, action)| (*key, *action));
    alone
        .chain(chorded)
        .find(|(_, action)| is(*action))
        .map(|(key, _)| key)
}

/// How to work `control` from the keyboard, in words.
pub fn how_to(control: Control) -> Option<String> {
    let key = key_for(control, None)?;
    let is_loop = matches!(control, Control::Deck(_, DeckControl::Loop));
    let action = action_for(key, None)?;
    Some(match action {
        KeyAction::Press(_) if is_loop => {
            format!("{key}; with option, slide or press arrows to resize; with shift, roll")
        }
        KeyAction::PressOrRide(pressed, _) if pressed == control => key.to_owned(),
        KeyAction::Press(_) => key.to_owned(),
        _ => format!("hold {key} and slide"),
    })
}
