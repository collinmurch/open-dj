//! The user's settings, in one place for all of the app.
//!
//! Whatever depends on a setting observes the store, and is told when the file says something new.

use crate::actions::OpenSettings;
use anyhow::anyhow;
use gpui::{App, Global, SharedString, prelude::*};
use settings::Settings;
use std::path::{Path, PathBuf};

/// Lets the user edit a file.
pub type Edit = Box<dyn Fn(&Path, &App)>;

pub(crate) struct SettingsStore {
    path: PathBuf,
    edit: Edit,
    current: Result<Settings, SharedString>,
}

impl Global for SettingsStore {}

impl SettingsStore {
    pub(crate) fn init(path: PathBuf, edit: Edit, cx: &mut App) {
        let made = settings::create(&path);
        let current = shown(made.and_then(|()| Settings::read(&path)));
        cx.set_global(Self {
            path,
            edit,
            current,
        });
        cx.on_action(|_: &OpenSettings, cx| Self::edit(cx));
    }

    /// Fails if the file cannot be read as it is now, and says why.
    pub(crate) fn get(cx: &App) -> anyhow::Result<&Settings> {
        let current = cx.global::<Self>().current.as_ref();
        current.map_err(|problem| anyhow!("{problem}"))
    }

    /// Reads the file again. Observers hear of it only if it has changed.
    pub(crate) fn reload(cx: &App) {
        let path = cx.global::<Self>().path.clone();
        let read = cx.background_spawn(async move { shown(Settings::read(&path)) });
        cx.spawn(async move |cx| {
            let read = read.await;
            cx.update(|cx| Self::update(read, cx));
        })
        .detach();
    }

    fn update(current: Result<Settings, SharedString>, cx: &mut App) {
        if cx.global::<Self>().current != current {
            cx.global_mut::<Self>().current = current;
        }
    }

    fn edit(cx: &mut App) {
        // It may have been deleted since.
        let store = cx.global::<Self>();
        match settings::create(&store.path) {
            Ok(()) => (store.edit)(&store.path, cx),
            Err(error) => Self::update(shown(Err(error)), cx),
        }
    }
}

/// With a problem in the words that the user is to see.
fn shown(read: anyhow::Result<Settings>) -> Result<Settings, SharedString> {
    read.map_err(|error| format!("{error:#}").into())
}
