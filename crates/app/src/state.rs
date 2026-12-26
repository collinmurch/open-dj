//! What the app remembers by itself. What the user writes down for it is in `settings`.

use crate::layout::Layout;
use host::Route;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// Choices that outlive the window.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub outputs: Route,
    pub layout: Layout,
    pub headphone_volume: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            outputs: Route::default(),
            layout: Layout::default(),
            headphone_volume: 1.0,
        }
    }
}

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
