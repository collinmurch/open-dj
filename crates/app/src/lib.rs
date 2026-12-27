mod actions;
mod assets;
mod browser;
mod control;
mod deck;
mod dragging;
mod hands;
mod keyboard;
mod keys;
mod language;
mod layout;
mod list;
mod loops;
mod menus;
mod mix;
mod mix_panel;
mod mixer;
mod mixes;
mod motion;
mod outputs;
mod page;
mod panes;
mod performance;
mod playback;
mod pointer;
mod reading;
mod rehearsal;
mod scroll;
mod settings_store;
mod sidebar;
mod sliders;
mod state;
mod status;
mod tabs;
mod theme;
mod title_bar;
mod view;
mod waveform;
mod widgets;

pub use assets::Assets;
pub use control::{Bus, Control, DeckControl};
pub use keys::{CHORDS, KEYMAP, KeyAction};
pub use language::{Act, Line, Parser, without_comment};
pub use layout::Edge;
pub use mix::Mix;
pub use tabs::Tab;
pub use view::{DjView, Parts};

use gpui::{App, Pixels, Point, Size, point, px, size};
use settings_store::SettingsStore;
use std::path::PathBuf;

/// Unless the screen is smaller.
pub const USUAL_WINDOW: Size<Pixels> = size(px(1728.0), px(1080.0));
/// The smallest window that shows every control.
pub const SMALLEST_WINDOW: Size<Pixels> = size(px(1152.0), px(640.0));
/// Where the system draws the buttons that close, minimize and zoom, level with the title bar's own.
pub const TRAFFIC_LIGHTS: Point<Pixels> = point(px(13.0), px(13.0));

/// Everything that is ready before there is a window. The user's settings are in the file at
/// `settings`, which is made if need be.
pub fn init(settings: PathBuf, cx: &mut App) -> anyhow::Result<()> {
    assets::load_fonts(cx)?;
    SettingsStore::init(settings, cx);
    actions::init(cx);
    menus::init(cx);
    Ok(())
}
