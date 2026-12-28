//! What the app asks of macOS besides sound: the user's text editor, and the media keys.

mod mac;

pub use mac::Mac;

use std::path::Path;

/// Pressed on a keyboard, on headphones or in Control Center.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKey {
    Play,
    Pause,
    /// Play if paused, or pause if playing.
    PlayPause,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub is_paused: bool,
}

/// Called for every media key, on any thread.
pub type Heard = Box<dyn Fn(MediaKey) + Send + Sync>;

/// This machine's system, or a fake one.
pub trait Desktop: Send + Sync {
    /// Opens a file in the user's text editor. May be slow, so call it in the background.
    fn edit(&self, file: &Path) -> anyhow::Result<()>;

    /// Replaces any previous listener.
    fn hear_keys(&self, heard: Heard);

    /// Reports what is playing, if anything. macOS sends media keys to the app that last reported
    /// playing.
    fn show(&self, playing: Option<&NowPlaying>);
}
