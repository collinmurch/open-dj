mod assets;
mod browser;
mod control;
mod deck;
mod keys;
mod language;
mod layout;
mod mix;
mod mix_panel;
mod mixer;
mod outputs;
mod performance;
mod reading;
mod rehearsal;
mod settings;
mod theme;
mod view;
mod waveform;
mod widgets;

pub use assets::{Assets, load_fonts};
pub use control::{Bus, Control, DeckControl};
pub use keys::{CHORDS, KEYMAP, KeyAction};
pub use language::{Act, Line, Parser, without_comment};
pub use layout::Edge;
pub use mix::Mix;
pub use view::{DjView, OpenFolder, OpenMix, Parts};

use gpui::{Pixels, Size, px, size};

/// Unless the screen is smaller.
pub const USUAL_WINDOW: Size<Pixels> = size(px(1440.0), px(860.0));
/// The smallest window that shows every control.
pub const SMALLEST_WINDOW: Size<Pixels> = size(px(1116.0), px(640.0));
