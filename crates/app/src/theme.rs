//! How everything looks: the only place for colours, sizes and corners. A part of the interface asks
//! for what something is, such as `selected`, and never for a colour or a number of its own.
//!
//! What shows sound is square, and what is pressed has round corners. The decks' accents are the only
//! hues, besides `warning`, so that colour always says which deck.

#![expect(clippy::disallowed_methods, reason = "colours are named here")]

use engine::DeckId;
use gpui::{Font, FontFeatures, HighlightStyle, Hsla, Pixels, StrikethroughStyle, px, rgb, white};
use std::sync::{Arc, LazyLock};

/// The system's own.
pub const TEXT_FONT: &str = ".SystemUIFont";
/// For the text of a mix, which is lined up by its characters.
pub const CODE_FONT: &str = "Lilex";

/// Captions, and the keys on controls.
pub const CAPTION: Pixels = px(10.0);
/// Words on the buttons of a deck.
pub const LABEL: Pixels = px(11.0);
/// The text of a mix, whose letters are wide.
pub const CODE: Pixels = px(12.0);
/// Everything else.
pub const BODY: Pixels = px(13.0);
/// The one number on a deck to be read from afar.
pub const DISPLAY: Pixels = px(26.0);

/// The corners of what is pressed, and of what floats.
pub const ROUND: Pixels = px(6.0);
/// The same, for what is small or is inside something with round corners.
pub const SLIGHTLY_ROUND: Pixels = px(4.0);

/// The height of a button in the title bar, and of anything else that is not played.
pub const BUTTON: Pixels = px(26.0);
/// The height of what is said over a pane, with room for such a button.
pub const NOTICE: Pixels = px(36.0);
/// The height of a button that is played.
pub const PAD: Pixels = px(34.0);

/// From the edge of a pane to what is in it, and between its parts.
pub const INSET: f32 = 12.0;
/// Between two panes.
pub const HAIRLINE: f32 = 1.0;
/// The height of a line between two groups in one list, with what is clear around it.
pub const SEPARATOR: f32 = 9.0;

/// Digits as wide as each other, so that nothing moves as they change.
pub fn digits() -> Font {
    static DIGITS: LazyLock<Font> = LazyLock::new(|| Font {
        features: FontFeatures(Arc::new(vec![("tnum".into(), 1)])),
        ..gpui::font(TEXT_FONT)
    });
    DIGITS.clone()
}

/// Behind everything.
pub fn pane() -> Hsla {
    rgb(0x17191e).into()
}

/// The title bar, which is a little nearer than the panes, as the system's own are.
pub fn bar() -> Hsla {
    rgb(0x22252c).into()
}

/// Sunk into a pane: where sound is drawn, and what slides along.
pub fn well() -> Hsla {
    rgb(0x0c0d10).into()
}

/// Between two panes, and around what floats over them.
pub fn hairline() -> Hsla {
    rgb(0x2c3038).into()
}

/// Down the side of a block of text, whatever is behind it.
pub fn guide() -> Hsla {
    white().opacity(0.1)
}

/// A button.
pub fn raised() -> Hsla {
    rgb(0x252932).into()
}

/// A button that is pointed at.
pub fn hovered() -> Hsla {
    rgb(0x343a46).into()
}

/// A row that is pointed at, which is always fainter than one that is `selected`.
pub fn row_hovered() -> Hsla {
    rgb(0x1f2229).into()
}

/// The row that keys act on, or that is happening.
pub fn selected() -> Hsla {
    rgb(0x343a46).into()
}

/// What is moved along a slider, while nobody does.
pub fn handle() -> Hsla {
    rgb(0x4d5462).into()
}

/// The brightest there is: a playhead, or what is in hand. Fainter, it lights what is under it.
pub fn bright() -> Hsla {
    white()
}

pub fn text() -> Hsla {
    rgb(0xe8eaed).into()
}

pub fn muted() -> Hsla {
    rgb(0x9096a1).into()
}

/// Beside what is read, for when it is looked for.
pub fn faint() -> Hsla {
    rgb(0x5f6673).into()
}

/// What is written, but will not be done.
pub fn cancelled() -> HighlightStyle {
    HighlightStyle {
        color: Some(faint()),
        strikethrough: Some(StrikethroughStyle {
            thickness: px(1.0),
            color: Some(faint()),
        }),
        ..HighlightStyle::default()
    }
}

/// On something bright.
pub fn ink() -> Hsla {
    rgb(0x0c0d10).into()
}

/// Far from both accents.
pub fn warning() -> Hsla {
    rgb(0xff4b6b).into()
}

pub fn accent(deck: DeckId) -> Hsla {
    match deck {
        DeckId::A => rgb(0xff9142).into(),
        DeckId::B => rgb(0x3fbdf5).into(),
    }
}

/// A beat of a deck's track. Not grey, as what is between two panes is.
pub fn beat(deck: DeckId) -> Hsla {
    accent(deck).opacity(0.5)
}

/// Low, mid and high, drawn back to front.
pub fn bands(deck: DeckId) -> [Hsla; 3] {
    let accent = accent(deck);
    [0.32, 0.55, 0.86].map(|lightness| Hsla {
        l: lightness,
        ..accent
    })
}
