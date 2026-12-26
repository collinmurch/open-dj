use anyhow::ensure;
use desktop::{Desktop, Heard, MediaKey, NowPlaying};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// A pretend system, with a text editor and media keys, that remembers what it is told.
#[derive(Default)]
pub struct Desk {
    edited: Mutex<Option<PathBuf>>,
    heard: Mutex<Option<Heard>>,
    playing: Mutex<Option<NowPlaying>>,
}

impl Desk {
    /// The file last opened in a text editor.
    pub fn edited(&self) -> Option<PathBuf> {
        get(&self.edited)
    }

    pub fn playing(&self) -> Option<NowPlaying> {
        get(&self.playing)
    }

    pub fn press(&self, key: MediaKey) {
        let heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(heard) = heard.as_ref() {
            heard(key);
        }
    }
}

impl Desktop for Desk {
    fn edit(&self, file: &Path) -> anyhow::Result<()> {
        ensure!(file.exists(), "{} does not exist", file.display());
        set(&self.edited, Some(file.to_owned()));
        Ok(())
    }

    fn hear_keys(&self, heard: Heard) {
        set(&self.heard, Some(heard));
    }

    fn show(&self, playing: Option<&NowPlaying>) {
        set(&self.playing, playing.cloned());
    }
}

fn get<T: Clone>(mutex: &Mutex<T>) -> T {
    mutex.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn set<T>(mutex: &Mutex<T>, value: T) {
    *mutex.lock().unwrap_or_else(PoisonError::into_inner) = value;
}
