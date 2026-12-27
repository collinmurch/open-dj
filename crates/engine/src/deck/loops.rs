//! Going round a part of the track again and again.

use super::Deck;
use crate::range;

/// A stretch of the track that repeats, in source frames.
#[derive(Clone, Copy, Debug)]
pub(super) struct Loop {
    pub(super) start: f64,
    pub(super) beats: f64,
    pub(super) end: f64,
    /// Of a roll, how much of the track has gone by unheard.
    pub(super) missed: Option<f64>,
}

impl Deck {
    pub(super) fn start_loop(&mut self, beats: f64, rolling: bool) {
        let Some(grid) = self.grid() else { return };
        let beats = beats.clamp(*range::LOOP.start(), *range::LOOP.end());
        let start = match self.looping {
            Some(looping) => grid.beat_at(looping.start),
            // A short loop starts from a part of a beat as long as it is.
            None => {
                let part = beats.min(1.0);
                libm::round(grid.beat_at(self.position) / part) * part
            }
        };
        self.looping = Some(Loop {
            start: grid.frame_at(start),
            beats,
            end: grid.frame_at(start + beats),
            missed: rolling.then(|| {
                self.looping
                    .and_then(|looping| looping.missed)
                    .unwrap_or(0.0)
            }),
        });
    }

    /// Goes back to the start of a loop that has come to its end, or is `early` by so many beats.
    /// Returns by how many beats.
    pub fn go_round(&mut self, early: f64) -> f64 {
        let Some(Loop {
            start, beats, end, ..
        }) = self.looping
        else {
            return 0.0;
        };
        let rounds = libm::floor((self.position - start) / (end - start) + early / beats);
        if !self.playing || self.is_held() || rounds < 1.0 {
            return 0.0;
        }
        let back = rounds * (end - start);
        self.jump(self.position - back);
        if let Some(Loop {
            missed: Some(missed),
            ..
        }) = &mut self.looping
        {
            *missed += back;
        }
        rounds * beats
    }

    /// Goes to where the track would be without its roll. Returns by how many beats.
    pub fn end_roll(&mut self) -> f64 {
        let Some(missed) = self.looping.and_then(|looping| looping.missed) else {
            return 0.0;
        };
        self.looping = None;
        if missed == 0.0 {
            return 0.0;
        }
        let before = self.beat();
        self.jump(
            (self.position + missed).min(self.track.as_ref().map_or(0.0, |track| track.len())),
        );
        let after = self.beat();
        after
            .zip(before)
            .map_or(0.0, |(after, before)| after - before)
    }
}
