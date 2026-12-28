//! What a user does to files, outside of the app.

use super::{MUSIC, SETTINGS, Session, WINDOW};
use crate::fixture::Fixture;
use anyhow::{Context as _, ensure};
use gpui::{AppContext as _, Empty};
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
};

const MIXES: &str = "mixes";
const ELSEWHERE: &str = "elsewhere";

impl Session {
    /// Replaces the library with synthetic tracks, through real files and a real scan.
    pub fn make_library(&mut self, fixtures: &[Fixture<'_>]) -> anyhow::Result<()> {
        let folder = self.output.join(MUSIC);
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        fs::create_dir_all(&folder)?;
        thread::scope(|scope| {
            let folder = &folder;
            let writers = fixtures
                .iter()
                .map(|fixture| scope.spawn(move || fixture.write(folder)))
                .collect::<Vec<_>>();
            writers
                .into_iter()
                .try_for_each(|writer| writer.join().expect("a writer panicked").map(drop))
        })?;
        self.open_folder(&folder)
    }

    /// Makes a synthetic track that is not in the library.
    pub fn make_track(&self, fixture: &Fixture<'_>) -> anyhow::Result<PathBuf> {
        let folder = self.output.join(ELSEWHERE);
        fs::create_dir_all(&folder)?;
        fixture.write(&folder)
    }

    /// Saves other settings from another app, then comes back to this one.
    pub fn change_settings(&mut self, text: &str) -> anyhow::Result<()> {
        fs::write(self.output.join(SETTINGS), text)?;
        let elsewhere = self.cx.open_window(WINDOW, |_, cx| cx.new(|_| Empty))?;
        for window in [elsewhere.into(), self.window.into()] {
            self.cx
                .update_window(window, |_, window, _| window.activate_window())?;
            self.cx.run_until_parked();
        }
        elsewhere.update(&mut self.cx, |_, window, _| window.remove_window())?;
        self.settle()
    }

    /// Copies a mix, so that it can be edited, and returns where it is.
    pub fn copy_mix(&self, path: &Path) -> anyhow::Result<PathBuf> {
        let folder = self.output.join(MIXES);
        fs::create_dir_all(&folder)?;
        let copy = folder.join(path.file_name().context("a mix has a name")?);
        // One that is missing is for the app to find out.
        if path.exists() {
            fs::copy(path, &copy)?;
        }
        Ok(copy)
    }

    /// Puts other words in the file last opened in the text editor, and saves it there.
    pub fn edit(&mut self, words: &str, others: &str) -> anyhow::Result<()> {
        let file = self.desk.edited();
        let file = file.context("nothing is open in the text editor")?;
        ensure!(
            file.starts_with(&self.output),
            "{} is not a copy",
            file.display()
        );
        let text = fs::read_to_string(&file)?;
        let count = text.matches(words).count();
        ensure!(count == 1, "{words:?} is there {count} times");
        fs::write(&file, text.replace(words, others))?;
        self.desk.tell_of(&file);
        self.settle()
    }

    /// Deletes the tracks that were made up for it, which take far more room than all else that it leaves.
    pub fn delete_tracks(&self) -> anyhow::Result<()> {
        for folder in [MUSIC, ELSEWHERE].map(|name| self.output.join(name)) {
            if folder.exists() {
                fs::remove_dir_all(folder)?;
            }
        }
        Ok(())
    }
}
