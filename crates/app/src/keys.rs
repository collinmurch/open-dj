use crate::{Control, DeckControl};
use engine::{Band, DeckId};

/// Option, as a held key in `CHORDS`.
pub const OPTION: &str = "alt";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyAction {
    /// Acts on key down, for what must be in time.
    Press(Control),
    /// Puts a control under the trackpad while held. Tapped twice, flips it.
    Ride(Control),
    /// Tapped, jumps by beats. Held, moves the track under the trackpad.
    Track(DeckId),
    /// Moves through the library with the trackpad while held.
    Browse,
    Crossfade(f32),
    MoveSelection(isize),
    /// Multiplies the length of held loops.
    ResizeLoops(f64),
}

impl KeyAction {
    /// What it does while a loop is held. Up is longer, as up is more everywhere else.
    pub fn with_loop_held(self) -> Self {
        match self {
            Self::MoveSelection(rows) => Self::ResizeLoops(if rows < 0 { 2.0 } else { 0.5 }),
            other => other,
        }
    }
}

const fn press(deck: DeckId, control: DeckControl) -> KeyAction {
    KeyAction::Press(Control::Deck(deck, control))
}

const fn ride(deck: DeckId, control: DeckControl) -> KeyAction {
    KeyAction::Ride(Control::Deck(deck, control))
}

/// All under the left hand but the arrows, since the right is on the trackpad. Deck A has the top
/// two rows and deck B the bottom two, with the sliders in the middle so that each is next to its
/// twin.
pub const KEYMAP: [(&str, KeyAction); 27] = {
    use DeckControl::*;
    use DeckId::*;
    use KeyAction::*;
    [
        ("1", press(A, Cue)),
        ("2", press(A, Play)),
        ("3", press(A, Sync)),
        ("4", Track(A)),
        ("5", press(A, Loop)),
        ("q", ride(A, Eq(Band::High))),
        ("w", ride(A, Eq(Band::Mid))),
        ("e", ride(A, Eq(Band::Low))),
        ("r", ride(A, Fader)),
        ("t", ride(A, Filter)),
        ("a", ride(B, Eq(Band::High))),
        ("s", ride(B, Eq(Band::Mid))),
        ("d", ride(B, Eq(Band::Low))),
        ("f", ride(B, Fader)),
        ("g", ride(B, Filter)),
        ("z", press(B, Cue)),
        ("x", press(B, Play)),
        ("c", press(B, Sync)),
        ("v", Track(B)),
        ("b", press(B, Loop)),
        ("space", Ride(Control::Crossfader)),
        ("`", Ride(Control::HeadphoneMix)),
        ("tab", Browse),
        ("up", MoveSelection(-1)),
        ("down", MoveSelection(1)),
        ("left", ResizeLoops(0.5)),
        ("right", ResizeLoops(2.0)),
    ]
};

/// What the second key does while the first is held. `q` is always deck A, and `a` deck B. Option
/// has neither, nor `w`: beside it is command, which would quit or close the window.
pub const CHORDS: [(&str, &str, KeyAction); 16] = {
    use DeckControl::*;
    use DeckId::*;
    use KeyAction::Crossfade;
    [
        ("tab", "q", press(A, Load)),
        ("tab", "a", press(B, Load)),
        ("space", "q", Crossfade(0.0)),
        ("space", "a", Crossfade(1.0)),
        ("`", "q", press(A, Monitor)),
        ("`", "a", press(B, Monitor)),
        (OPTION, "4", ride(A, Tempo)),
        (OPTION, "5", ride(A, Loop)),
        (OPTION, "e", ride(A, Key)),
        (OPTION, "r", ride(A, Trim)),
        (OPTION, "t", ride(A, Echo)),
        (OPTION, "v", ride(B, Tempo)),
        (OPTION, "b", ride(B, Loop)),
        (OPTION, "d", ride(B, Key)),
        (OPTION, "f", ride(B, Trim)),
        (OPTION, "g", ride(B, Echo)),
    ]
};

/// A key, and what to hold with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    held: Option<&'static str>,
    pub key: &'static str,
}

impl Shortcut {
    /// As drawn on a control.
    pub fn label(self) -> String {
        let held = match self.held {
            Some(OPTION) => "⌥",
            Some(held) => held,
            None => "",
        };
        format!("{held}{}", self.key)
    }

    /// As told to screen readers.
    pub fn spoken(self) -> String {
        let held = self.held.map(|held| format!("{held}+"));
        held.unwrap_or_default() + self.key
    }
}

/// The key itself, and whether shift is held. macOS reports a shifted digit as its symbol.
pub fn without_shift(key: &str, shift: bool) -> (&str, bool) {
    match key {
        "~" => ("`", true),
        "!" => ("1", true),
        "@" => ("2", true),
        "#" => ("3", true),
        "$" => ("4", true),
        "%" => ("5", true),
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

pub fn key_for(control: Control, chord: Option<&str>) -> Option<Shortcut> {
    key_that(chord, |action| match action {
        KeyAction::Press(used) | KeyAction::Ride(used) => used == control,
        KeyAction::Track(id) => control == Control::Deck(id, DeckControl::Waveform),
        _ => false,
    })
}

/// The key whose action matches `is`: alone, or with one that is held or has to be.
pub fn key_that(chord: Option<&str>, is: impl Fn(KeyAction) -> bool) -> Option<Shortcut> {
    let alone = KEYMAP.iter().find(|(_, action)| is(*action));
    let alone = alone.map(|(key, _)| Shortcut { held: None, key });
    alone.or_else(|| {
        let (held, key, _) = CHORDS.iter().find(|(.., action)| is(*action))?;
        // These two show what they do only while they are held.
        let is_shown_when_held = ["tab", "space"].contains(held);
        if is_shown_when_held && chord != Some(held) {
            return None;
        }
        let held = (!is_shown_when_held).then_some(*held);
        Some(Shortcut { held, key })
    })
}

/// How far right a control's key is.
pub fn across(control: Control) -> Option<f32> {
    // Each row of a keyboard starts further right than the one above.
    const ROWS: [(&str, f32); 4] = [
        ("12345", 0.0),
        ("qwert", 0.5),
        ("asdfg", 0.75),
        ("zxcvb", 1.25),
    ];
    let key = key_for(control, None)?.key;
    ROWS.iter()
        .find_map(|(row, start)| Some(row.find(key)? as f32 + start))
}

pub fn how_to(control: Control) -> Option<String> {
    let shortcut = key_for(control, None)?;
    let label = shortcut.label();
    let is_loop = matches!(control, Control::Deck(_, DeckControl::Loop));
    Some(match action_for(shortcut.key, shortcut.held)? {
        KeyAction::Press(_) if is_loop => {
            format!("{label}; with ⌥, slide or press arrows to resize; with shift, roll")
        }
        KeyAction::Press(_) => label,
        KeyAction::Ride(_) if control.away().is_some() => {
            format!("hold {label} and slide; with shift, flip while held")
        }
        _ => format!("hold {label} and slide"),
    })
}
