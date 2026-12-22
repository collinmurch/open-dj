mod control;
mod theme;
mod view;
mod waveform;

pub use control::{Control, DeckControl, KEYMAP, KeyAction};
pub use view::DjView;

use gpui::{App, Pixels, Size, px, size};
use std::borrow::Cow;

/// The smallest window that shows every control.
pub const SMALLEST_WINDOW: Size<Pixels> = size(px(960.0), px(640.0));

pub fn load_fonts(cx: &App) -> anyhow::Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Lilex-Regular.ttf")),
    ])
}
