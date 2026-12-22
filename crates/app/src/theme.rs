use engine::DeckId;
use gpui::{Hsla, rgb};

pub const TEXT_FONT: &str = "IBM Plex Sans";
pub const NUMBER_FONT: &str = "Lilex";

pub fn background() -> Hsla {
    rgb(0x0f1013).into()
}

pub fn panel() -> Hsla {
    rgb(0x17191e).into()
}

pub fn raised() -> Hsla {
    rgb(0x23262d).into()
}

pub fn hovered() -> Hsla {
    rgb(0x30343d).into()
}

pub fn text() -> Hsla {
    rgb(0xe8eaed).into()
}

pub fn muted() -> Hsla {
    rgb(0x858b96).into()
}

pub fn warning() -> Hsla {
    rgb(0xff6b5e).into()
}

pub fn accent(deck: DeckId) -> Hsla {
    match deck {
        DeckId::A => rgb(0xff9142).into(),
        DeckId::B => rgb(0x3fbdf5).into(),
    }
}

/// Low, mid and high, drawn back to front.
pub fn bands(deck: DeckId) -> [Hsla; 3] {
    let accent = accent(deck);
    [0.32, 0.55, 0.86].map(|lightness| Hsla {
        l: lightness,
        ..accent
    })
}
