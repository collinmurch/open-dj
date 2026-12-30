use super::{lock, shared::Shared};
use engine::Track;
use library::{Entry, Library};
use std::sync::{Arc, Mutex};

pub(super) struct Reads {
    pub(super) library: Mutex<Library>,
    shared: Shared,
}

impl Reads {
    pub(super) fn new(library: Library) -> Self {
        Self {
            library: Mutex::new(library),
            shared: Shared::default(),
        }
    }

    pub(super) async fn outline(&self, entry: &Entry) -> anyhow::Result<Track> {
        if let Some(track) = lock(&self.library).outline(entry.id)? {
            return Ok(track);
        }
        Ok(self.track(entry).await?.outline())
    }

    pub(super) async fn track(&self, entry: &Entry) -> anyhow::Result<Arc<Track>> {
        self.shared
            .track(entry.id, || read(&self.library, entry))
            .await
    }
}

/// Reads a file, and stores what that teaches for next time.
fn read(library: &Mutex<Library>, entry: &Entry) -> anyhow::Result<Track> {
    let known = lock(library).outline(entry.id)?;
    let is_known = known.is_some();
    let track = analysis::read(entry.id, &entry.path, known)?;
    if !is_known {
        lock(library).record(&track)?;
    }
    Ok(track)
}
