//! The user's settings, in one place for all of the app.
//!
//! Whatever depends on a setting observes the store, and is told when the file says something new.

use anyhow::anyhow;
use gpui::{App, Global, SharedString, prelude::*};
use settings::Settings;
use std::path::PathBuf;

pub(crate) struct SettingsStore {
    path: PathBuf,
    current: Result<Settings, SharedString>,
}

impl Global for SettingsStore {}

impl SettingsStore {
    pub(crate) fn init(path: PathBuf, cx: &mut App) {
        let made = settings::create(&path);
        let current = shown(made.and_then(|()| Settings::read(&path)));
        cx.set_global(Self { path, current });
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

    /// The file, for the user to edit. It is made again if it has been deleted since.
    pub(crate) fn file(cx: &App) -> anyhow::Result<PathBuf> {
        let path = &cx.global::<Self>().path;
        settings::create(path)?;
        Ok(path.clone())
    }
}

/// With a problem in the words that the user is to see.
fn shown(read: anyhow::Result<Settings>) -> Result<Settings, SharedString> {
    read.map_err(|error| format!("{error:#}").into())
}
