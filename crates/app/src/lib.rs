mod assets;
mod browser;
mod control;
mod deck;
mod keys;
mod layout;
mod mixer;
mod outputs;
mod settings;
mod theme;
mod view;
mod waveform;
mod widgets;

pub use assets::{Assets, load_fonts};
pub use control::{Bus, Control, DeckControl};
pub use keys::{CHORDS, KEYMAP, KeyAction};
pub use layout::Edge;
pub use view::{DjView, OpenFolder, Parts};

use gpui::{Pixels, Size, px, size};

/// The smallest window that shows every control.
pub const SMALLEST_WINDOW: Size<Pixels> = size(px(1024.0), px(640.0));
