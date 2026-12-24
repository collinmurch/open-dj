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
mod motion;
mod outputs;
mod performance;
mod reading;
mod rehearsal;
mod scroll;
mod settings;
mod theme;
mod title_bar;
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

use gpui::{Pixels, Point, Size, point, px, size};

/// Unless the screen is smaller.
pub const USUAL_WINDOW: Size<Pixels> = size(px(1440.0), px(860.0));
/// The smallest window that shows every control.
pub const SMALLEST_WINDOW: Size<Pixels> = size(px(1116.0), px(640.0));
/// Where the system draws the buttons that close, minimize and zoom, level with the title bar's own.
pub const TRAFFIC_LIGHTS: Point<Pixels> = point(px(13.0), px(13.0));
