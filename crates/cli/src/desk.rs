use anyhow::ensure;
use desktop::{Changed, Desktop, Heard, MediaKey, NowPlaying, Watch};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, Weak},
};

/// A fake system that records what it is told.
#[derive(Default)]
pub struct Desk {
    edited: Mutex<Option<PathBuf>>,
    revealed: Mutex<Option<PathBuf>>,
    heard: Mutex<Option<Heard>>,
    playing: Mutex<Option<NowPlaying>>,
    /// Watched files, and who to tell. Dropping a watch ends it.
    watched: Mutex<Vec<(PathBuf, Weak<Changed>)>>,
}

impl Desk {
    pub fn edited(&self) -> Option<PathBuf> {
        get(&self.edited)
    }

    pub fn revealed(&self) -> Option<PathBuf> {
        get(&self.revealed)
    }

    pub fn playing(&self) -> Option<NowPlaying> {
        get(&self.playing)
    }

    /// Tells the watchers of a file that it has changed.
    pub fn tell_of(&self, file: &Path) {
        let mut watched = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        watched.retain(|(_, changed)| changed.strong_count() > 0);
        let of_file = watched.iter().filter(|(path, _)| path == file);
        for changed in of_file.filter_map(|(_, changed)| changed.upgrade()) {
            changed();
        }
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

    fn reveal(&self, file: &Path) -> anyhow::Result<()> {
        ensure!(file.exists(), "{} does not exist", file.display());
        set(&self.revealed, Some(file.to_owned()));
        Ok(())
    }

    fn watch(&self, file: &Path, changed: Changed) -> anyhow::Result<Watch> {
        let changed = Arc::new(changed);
        let mut watched = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        watched.push((file.to_owned(), Arc::downgrade(&changed)));
        Ok(Box::new(changed))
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
