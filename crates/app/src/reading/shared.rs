use engine::{Track, TrackId};
use futures_channel::oneshot;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

type Answer = Result<Arc<Track>, String>;

#[derive(Default)]
pub(super) struct Shared {
    waiting: Mutex<HashMap<TrackId, Vec<oneshot::Sender<Answer>>>>,
}

impl Shared {
    /// The first worker decodes. Other requests for the same file yield their workers.
    pub(super) async fn track(
        &self,
        id: TrackId,
        decode: impl FnOnce() -> anyhow::Result<Track>,
    ) -> anyhow::Result<Arc<Track>> {
        let waiting = {
            let mut pending = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(others) = pending.get_mut(&id) {
                let (sender, receiver) = oneshot::channel();
                others.push(sender);
                Some(receiver)
            } else {
                pending.insert(id, Vec::new());
                None
            }
        };
        if let Some(answer) = waiting {
            return answer.await?.map_err(anyhow::Error::msg);
        }
        let result = decode().map(Arc::new);
        let others = self
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id)
            .unwrap_or_default();
        for sender in others {
            let answer = result
                .as_ref()
                .cloned()
                .map_err(|error| format!("{error:#}"));
            let _ = sender.send(answer);
        }
        result
    }
}
