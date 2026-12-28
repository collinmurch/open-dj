//! The only place for colours, sizes and corners, each named by what it is for, such as `selected`.
//!
//! What shows sound is square, and what is pressed has round corners. The only hues are the decks'
//! accents and `warning`, so that colour always says which deck.

#![expect(clippy::disallowed_methods, reason = "colours are named here")]

use engine::DeckId;
use gpui::{Font, FontFeatures, HighlightStyle, Hsla, Pixels, StrikethroughStyle, px, rgb, white};
use std::sync::{Arc, LazyLock};

pub const TEXT_FONT: &str = ".SystemUIFont";
/// For the text of a mix, which lines up by character.
pub const CODE_FONT: &str = "Lilex";

/// Captions, and key hints.
pub const CAPTION: Pixels = px(10.0);
/// Labels on a deck's buttons.
pub const LABEL: Pixels = px(11.0);
/// The text of a mix, whose letters are wide.
pub const CODE: Pixels = px(12.0);
/// Everything else.
pub const BODY: Pixels = px(13.0);
/// The main number on a deck, readable from afar.
pub const DISPLAY: Pixels = px(26.0);

/// Corners of buttons, and of what floats.
pub const ROUND: Pixels = px(6.0);
/// Corners of what is small, or inside something with round corners.
pub const SLIGHTLY_ROUND: Pixels = px(4.0);

/// Height of a button in the title bar, and of anything else that is not played.
pub const BUTTON: Pixels = px(26.0);
/// Height of a notification, with room for a button in it.
pub const NOTIFICATION: Pixels = px(36.0);
/// Height of a button that is played.
pub const PAD: Pixels = px(34.0);

/// Space between a pane's edge and its content, and between its parts.
pub const INSET: f32 = 12.0;
/// Between two panes.
pub const HAIRLINE: f32 = 1.0;
/// Height of a separator in a list, including the space around it.
pub const SEPARATOR: f32 = 9.0;

/// Digits of equal width, so that nothing moves as they change.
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

/// The title bar, slightly nearer than the panes, like the system's own.
pub fn bar() -> Hsla {
    rgb(0x22252c).into()
}

/// Sunk into a pane: waveforms, and the grooves of sliders.
pub fn well() -> Hsla {
    rgb(0x0c0d10).into()
}

/// Between two panes, and around what floats.
pub fn hairline() -> Hsla {
    rgb(0x2c3038).into()
}

/// Beside a block of text, on any background.
pub fn guide() -> Hsla {
    white().opacity(0.1)
}

/// A button.
pub fn raised() -> Hsla {
    rgb(0x252932).into()
}

/// A button being pointed at.
pub fn hovered() -> Hsla {
    rgb(0x343a46).into()
}

/// A row being pointed at. Always fainter than `selected`.
pub fn row_hovered() -> Hsla {
    rgb(0x1f2229).into()
}

/// The row that keys act on, or that is happening.
pub fn selected() -> Hsla {
    rgb(0x343a46).into()
}

/// A slider's handle at rest.
pub fn handle() -> Hsla {
    rgb(0x4d5462).into()
}

/// The brightest: a playhead, or what is in hand. Fainter, it lights what is under it.
pub fn bright() -> Hsla {
    white()
}

pub fn text() -> Hsla {
    rgb(0xe8eaed).into()
}

pub fn muted() -> Hsla {
    rgb(0x9096a1).into()
}

/// For text that is only looked at when needed.
pub fn faint() -> Hsla {
    rgb(0x5f6673).into()
}

/// Lines of a mix that will not be performed.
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

/// Text on something bright.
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

/// A beat of a deck's track. Not grey, unlike the lines between panes.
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
