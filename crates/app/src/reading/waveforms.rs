use crate::waveform::Drawn;
use engine::{Track, TrackId};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};

const BUDGET: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Waveforms {
    preparing: HashMap<TrackId, Weak<Track>>,
    ready: HashMap<TrackId, Cached>,
    clock: u64,
    bytes: usize,
}

struct Cached {
    drawn: Drawn,
    audio: Weak<Track>,
    last: u64,
}

impl Waveforms {
    pub(super) fn get(&self, id: TrackId) -> Option<Drawn> {
        Some(self.ready.get(&id)?.drawn.clone())
    }

    pub(super) fn begin(&mut self, track: &Arc<Track>) -> bool {
        if let Some(cached) = self.ready.get_mut(&track.id) {
            self.clock += 1;
            cached.last = self.clock;
            cached.audio = Arc::downgrade(track);
            return false;
        }
        self.preparing
            .insert(track.id, Arc::downgrade(track))
            .is_none()
    }

    pub(super) fn finish(&mut self, drawn: Drawn) {
        let id = drawn.track.id;
        let Some(audio) = self.preparing.remove(&id) else {
            return;
        };
        self.clock += 1;
        self.bytes += drawn.waveform.bytes();
        self.ready.insert(
            id,
            Cached {
                drawn,
                audio,
                last: self.clock,
            },
        );
        while self.bytes > BUDGET {
            // The engine can still bring a pending or written track back to a deck.
            let inactive = self
                .ready
                .values()
                .filter(|cached| cached.audio.strong_count() == 0);
            let Some(oldest) = inactive.min_by_key(|cached| cached.last) else {
                break;
            };
            let id = oldest.drawn.track.id;
            self.bytes -= oldest.drawn.waveform.bytes();
            self.ready.remove(&id);
        }
    }
}
