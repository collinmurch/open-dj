use super::lock;
use engine::{Track, TrackId};
use futures_channel::oneshot;
use library::{Entry, Library};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

type Answer = Result<Arc<Track>, String>;

pub(super) struct Reads {
    pub(super) library: Mutex<Library>,
    waiting: Mutex<HashMap<TrackId, Vec<oneshot::Sender<Answer>>>>,
}

impl Reads {
    pub(super) fn new(library: Library) -> Self {
        Self {
            library: Mutex::new(library),
            waiting: Mutex::default(),
        }
    }

    pub(super) async fn outline(&self, entry: &Entry) -> anyhow::Result<Track> {
        if let Some(track) = lock(&self.library).outline(entry.id)? {
            return Ok(track);
        }
        Ok(self.track(entry).await?.outline())
    }

    /// The first worker decodes. Other requests for the same file yield their workers.
    pub(super) async fn track(&self, entry: &Entry) -> anyhow::Result<Arc<Track>> {
        let waiting = {
            let mut pending = lock(&self.waiting);
            if let Some(others) = pending.get_mut(&entry.id) {
                let (sender, receiver) = oneshot::channel();
                others.push(sender);
                Some(receiver)
            } else {
                pending.insert(entry.id, Vec::new());
                None
            }
        };
        if let Some(answer) = waiting {
            return answer.await?.map_err(anyhow::Error::msg);
        }
        let result = read(&self.library, entry).map(Arc::new);
        let others = lock(&self.waiting).remove(&entry.id).unwrap_or_default();
        for sender in others {
            let answer = result.as_ref().cloned().map_err(ToString::to_string);
            let _ = sender.send(answer);
        }
        result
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
