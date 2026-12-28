//! What the app asks of macOS besides sound: the user's text editor, the media keys, and file changes.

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

/// Called when a file may have changed, on any thread.
pub type Changed = Box<dyn Fn() + Send + Sync>;

/// Watches a file until dropped.
pub type Watch = Box<dyn Send>;

/// This machine's system, or a fake one.
pub trait Desktop: Send + Sync {
    /// Opens a file in the user's text editor. May be slow, so call it in the background.
    fn edit(&self, file: &Path) -> anyhow::Result<()>;

    /// Shows a file in the Finder.
    fn reveal(&self, file: &Path) -> anyhow::Result<()>;

    /// Reports every change to a file, even when a text editor saves by replacing it. May report too often.
    /// Slow to start, so call it in the background.
    fn watch(&self, file: &Path, changed: Changed) -> anyhow::Result<Watch>;

    /// Replaces any previous listener.
    fn hear_keys(&self, heard: Heard);

    /// Reports what is playing, if anything. macOS sends media keys to the app that last reported
    /// playing.
    fn show(&self, playing: Option<&NowPlaying>);
}
