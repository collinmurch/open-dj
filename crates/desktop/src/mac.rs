//! macOS, through the few functions of `mac.swift`.
#![expect(unsafe_code, reason = "Swift is called through C")]

use crate::{Changed, Desktop, Heard, MediaKey, NowPlaying, Watch};
use anyhow::{Context as _, bail, ensure};
use std::{
    ffi::{CStr, CString, OsStr, c_char, c_void},
    os::unix::ffi::OsStrExt as _,
    path::{Path, PathBuf},
    process::Command,
    ptr::{self, NonNull},
    sync::{Mutex, PoisonError},
};

// SAFETY: these match `mac.swift`.
unsafe extern "C" {
    fn desktop_app_for(file: *const c_char, app: *mut c_char, size: isize) -> bool;
    safe fn desktop_hear_keys(heard: extern "C" fn(u8));
    fn desktop_show(title: *const c_char, is_paused: bool);
    fn desktop_reveal(file: *const c_char);
    fn desktop_watch(
        file: *const c_char,
        changed: extern "C" fn(*const c_void),
        context: *const c_void,
    ) -> Option<NonNull<c_void>>;
    fn desktop_unwatch(watcher: NonNull<c_void>);
}

/// In the order that Swift numbers them.
const KEYS: [MediaKey; 3] = [MediaKey::Play, MediaKey::Pause, MediaKey::PlayPause];

/// There is one set of media keys, so one listener.
static HEARD: Mutex<Option<Heard>> = Mutex::new(None);

extern "C" fn pressed(key: u8) {
    let heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner);
    if let (Some(heard), Some(key)) = (heard.as_ref(), KEYS.get(usize::from(key))) {
        heard(*key);
    }
}

/// The default app for `file`, if there is one.
fn app_for(file: &Path) -> Option<PathBuf> {
    const LONGEST_PATH: usize = 1024;
    let file = CString::new(file.as_os_str().as_bytes()).ok()?;
    let mut app = [0u8; LONGEST_PATH];
    // SAFETY: `file` ends with a zero, and no more is written than there is room for.
    let is_found = unsafe {
        desktop_app_for(
            file.as_ptr(),
            app.as_mut_ptr().cast(),
            LONGEST_PATH as isize,
        )
    };
    let app = CStr::from_bytes_until_nul(&app).ok()?;
    is_found.then(|| OsStr::from_bytes(app.to_bytes()).into())
}

/// Swift's watcher, and the callback that it calls.
struct Watcher {
    swift: NonNull<c_void>,
    changed: *mut Changed,
}

// SAFETY: the watcher can be stopped from any thread, and the callback is `Send`.
unsafe impl Send for Watcher {}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: `watch` made both for this alone, and Swift never calls back once stopped.
        unsafe {
            desktop_unwatch(self.swift);
            drop(Box::from_raw(self.changed));
        }
    }
}

extern "C" fn file_changed(changed: *const c_void) {
    // SAFETY: `watch` gave this to Swift, and the `Watcher` frees it only after Swift has stopped.
    let changed = unsafe { &*changed.cast::<Changed>() };
    changed();
}

pub struct Mac {
    /// A file whose default app is the user's text editor. The default for plain text is often not
    /// the editor people chose.
    text: PathBuf,
}

impl Mac {
    pub fn new(text: PathBuf) -> Self {
        Self { text }
    }
}

impl Desktop for Mac {
    fn edit(&self, file: &Path) -> anyhow::Result<()> {
        let mut open = Command::new("/usr/bin/open");
        // Not the default app for `file`, since mixes open in this one.
        match app_for(&self.text) {
            Some(editor) => open.arg("-a").arg(editor),
            None => open.arg("-t"),
        };
        let output = open.arg(file).output().context("opening a text editor")?;
        let problem = String::from_utf8_lossy(&output.stderr);
        ensure!(output.status.success(), "{}", problem.trim());
        Ok(())
    }

    fn reveal(&self, file: &Path) -> anyhow::Result<()> {
        // The Finder would ignore a missing file without a word.
        ensure!(file.exists(), "{} does not exist", file.display());
        let file = CString::new(file.as_os_str().as_bytes())?;
        // SAFETY: the path ends with a zero, and Swift copies it.
        unsafe { desktop_reveal(file.as_ptr()) };
        Ok(())
    }

    fn watch(&self, file: &Path, changed: Changed) -> anyhow::Result<Watch> {
        // macOS reports real paths, not links.
        let file = file.canonicalize()?;
        let path = CString::new(file.as_os_str().as_bytes())?;
        let changed = Box::into_raw(Box::new(changed));
        // SAFETY: the path ends with a zero, and `changed` outlives the watcher.
        match unsafe { desktop_watch(path.as_ptr(), file_changed, changed.cast()) } {
            Some(swift) => Ok(Box::new(Watcher { swift, changed })),
            None => {
                // SAFETY: it was made above, and Swift did not keep it.
                drop(unsafe { Box::from_raw(changed) });
                bail!("macOS cannot watch {} for changes", file.display());
            }
        }
    }

    fn hear_keys(&self, heard: Heard) {
        *HEARD.lock().unwrap_or_else(PoisonError::into_inner) = Some(heard);
        desktop_hear_keys(pressed);
    }

    fn show(&self, playing: Option<&NowPlaying>) {
        let title = playing.map(|playing| CString::new(playing.title.as_str()).unwrap_or_default());
        let title = title.as_deref().map_or(ptr::null(), CStr::as_ptr);
        // SAFETY: the title ends with a zero and outlives the call, or is null, which means none.
        unsafe { desktop_show(title, playing.is_some_and(|playing| playing.is_paused)) }
    }
}
