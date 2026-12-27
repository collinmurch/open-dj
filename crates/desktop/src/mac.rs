//! macOS, through the few functions of `mac.swift`.
#![expect(unsafe_code, reason = "Swift is called through C")]

use crate::{Desktop, Heard, MediaKey, NowPlaying};
use anyhow::{Context as _, ensure};
use std::{
    ffi::{CStr, CString, OsStr, c_char},
    os::unix::ffi::OsStrExt as _,
    path::{Path, PathBuf},
    process::Command,
    ptr,
    sync::{Mutex, PoisonError},
};

// SAFETY: these are as `mac.swift` has them.
unsafe extern "C" {
    fn desktop_app_for(file: *const c_char, app: *mut c_char, size: isize) -> bool;
    safe fn desktop_hear_keys(heard: extern "C" fn(u8));
    fn desktop_show(title: *const c_char, is_paused: bool);
}

/// In the order that Swift numbers them.
const KEYS: [MediaKey; 3] = [MediaKey::Play, MediaKey::Pause, MediaKey::PlayPause];

/// There is one set of media keys, and so one listener.
static HEARD: Mutex<Option<Heard>> = Mutex::new(None);

extern "C" fn pressed(key: u8) {
    let heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner);
    if let (Some(heard), Some(key)) = (heard.as_ref(), KEYS.get(usize::from(key))) {
        heard(*key);
    }
}

/// The app that opens after a double click on `file`, if there is one.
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

/// The real system.
pub struct Mac {
    /// A file that the user's text editor opens. macOS has an editor for each kind of file, and the one
    /// for plain text is often not the one that people choose.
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
        // Not whichever app the file belongs to, as a mix belongs to this one.
        match app_for(&self.text) {
            Some(editor) => open.arg("-a").arg(editor),
            None => open.arg("-t"),
        };
        let output = open.arg(file).output().context("opening a text editor")?;
        let problem = String::from_utf8_lossy(&output.stderr);
        ensure!(output.status.success(), "{}", problem.trim());
        Ok(())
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
