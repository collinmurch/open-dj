//! The user's settings, in one place for the whole app. Whatever depends on one observes this.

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

    /// Fails, saying why, if the file cannot be read as it is now.
    pub(crate) fn get(cx: &App) -> anyhow::Result<&Settings> {
        let current = cx.global::<Self>().current.as_ref();
        current.map_err(|problem| anyhow!("{problem}"))
    }

    /// Reads the file again. Observers are told only if it has changed.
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

    /// The file to edit, created again if it has been deleted.
    pub(crate) fn file(cx: &App) -> anyhow::Result<PathBuf> {
        let path = &cx.global::<Self>().path;
        settings::create(path)?;
        Ok(path.clone())
    }
}

/// With any problem in words for the user.
fn shown(read: anyhow::Result<Settings>) -> Result<Settings, SharedString> {
    read.map_err(|error| format!("{error:#}").into())
}
