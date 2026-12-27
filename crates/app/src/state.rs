//! What the app remembers by itself. What the user writes down for it is in `settings`.

use crate::{DjView, layout::Layout};
use gpui::{AppContext as _, Context, Task};
use host::Route;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Choices that outlive the window.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub outputs: Route,
    pub panes: Layout,
    pub headphone_volume: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            outputs: Route::default(),
            panes: Layout::default(),
            headphone_volume: 1.0,
        }
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "it is read before there is a window, and saved in the background"
)]
impl State {
    /// Starts afresh if the file is missing or unreadable, as a player should always open.
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        Ok(fs::write(path, serde_json::to_vec_pretty(self)?)?)
    }
}

/// Where that is kept.
pub(crate) struct Memory {
    path: PathBuf,
    saving: Task<()>,
    /// Where it was last put, to be there next time.
    pub(crate) headphone_volume: f32,
}

impl Memory {
    pub(crate) fn new(path: PathBuf, headphone_volume: f32) -> Self {
        Self {
            path,
            saving: Task::ready(()),
            headphone_volume,
        }
    }
}

impl DjView {
    /// One save at a time, so that the latest is the one that lasts.
    pub(crate) fn save_state(&mut self, cx: &mut Context<Self>) {
        let state = State {
            outputs: self.outputs.wanted().clone(),
            panes: self.arrangement.layout().clone(),
            headphone_volume: self.memory.headphone_volume,
        };
        let path = self.memory.path.clone();
        let before = std::mem::replace(&mut self.memory.saving, Task::ready(()));
        self.memory.saving = cx.background_spawn(async move {
            before.await;
            state.save(&path).ok();
        });
    }
}
