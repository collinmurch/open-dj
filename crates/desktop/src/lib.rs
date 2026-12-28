//! What the app asks of the system besides sound: the user's text editor, the media
//! keys, and news of a file.

mod mac;

pub use mac::Mac;

use std::path::Path;

/// Pressed on a keyboard, on headphones or in Control Center.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKey {
    Play,
    Pause,
    /// Whichever of the two it is time for.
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

/// Goes on watching a file until it is dropped.
pub type Watch = Box<dyn Send>;

/// The system of this machine, or a pretend one.
pub trait Desktop: Send + Sync {
    /// Opens a file in the user's text editor. It may take a while, so ask away from the interface.
    fn edit(&self, file: &Path) -> anyhow::Result<()>;

    /// Hears of every change to a file, even one that puts another file in its place, as many text editors
    /// do. There may be news without a change. It may take a while to begin.
    fn watch(&self, file: &Path, changed: Changed) -> anyhow::Result<Watch>;

    /// From now on, and instead of whatever heard them before.
    fn hear_keys(&self, heard: Heard);

    /// Says what is playing, or that nothing is. The system gives the media keys to whichever app last
    /// said that it is playing something.
    fn show(&self, playing: Option<&NowPlaying>);
}
