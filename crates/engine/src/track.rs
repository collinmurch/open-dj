use crate::Frame;
use alloc::boxed::Box;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrackId(pub u64);

#[derive(Debug)]
pub struct Track {
    pub id: TrackId,
    pub sample_rate: f64,
    pub frames: Box<[Frame]>,
    pub grid: Option<BeatGrid>,
}

impl Track {
    pub fn len(&self) -> f64 {
        self.frames.len() as f64
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Silent outside the track.
    pub(crate) fn sample(&self, position: f64) -> Frame {
        let base = libm::floor(position);
        let t = (position - base) as f32;
        let base = base as i64;
        let at = |offset: i64| {
            usize::try_from(base + offset)
                .ok()
                .and_then(|index| self.frames.get(index))
                .copied()
                .unwrap_or_default()
        };
        interpolate([at(-1), at(0), at(1), at(2)], t)
    }
}

/// The sound `t` of the way from the second frame to the third.
pub fn interpolate([y0, y1, y2, y3]: [Frame; 4], t: f32) -> Frame {
    core::array::from_fn(|ch| {
        let a = -0.5 * y0[ch] + 1.5 * y1[ch] - 1.5 * y2[ch] + 0.5 * y3[ch];
        let b = y0[ch] - 2.5 * y1[ch] + 2.0 * y2[ch] - 0.5 * y3[ch];
        let c = 0.5 * (y2[ch] - y0[ch]);
        ((a * t + b) * t + c) * t + y1[ch]
    })
}

/// Every beat's position in source frames, so tempo changes need no special case.
#[derive(Clone, Debug, PartialEq)]
pub struct BeatGrid(Box<[f64]>);

impl BeatGrid {
    /// `None` unless there are at least two strictly increasing, finite beats.
    pub fn new(beats: impl Into<Box<[f64]>>) -> Option<Self> {
        let beats = beats.into();
        let valid = beats.len() >= 2
            && beats.iter().all(|beat| beat.is_finite())
            && beats.windows(2).all(|pair| pair[0] < pair[1]);
        valid.then_some(Self(beats))
    }

    pub fn beats(&self) -> &[f64] {
        &self.0
    }

    /// The fractional beat at a source frame, extrapolating past either end.
    pub fn beat_at(&self, frame: f64) -> f64 {
        let after = self.0.partition_point(|&beat| beat <= frame);
        let index = after.clamp(1, self.0.len() - 1) - 1;
        let (start, end) = (self.0[index], self.0[index + 1]);
        index as f64 + (frame - start) / (end - start)
    }

    pub fn frame_at(&self, beat: f64) -> f64 {
        let index = libm::floor(beat).clamp(0.0, (self.0.len() - 2) as f64) as usize;
        let (start, end) = (self.0[index], self.0[index + 1]);
        start + (beat - index as f64) * (end - start)
    }

    pub fn bpm(&self, sample_rate: f64) -> f64 {
        let span = self.0[self.0.len() - 1] - self.0[0];
        60.0 * sample_rate * (self.0.len() - 1) as f64 / span
    }
}
