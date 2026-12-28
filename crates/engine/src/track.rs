use crate::Frame;
use alloc::boxed::Box;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrackId(pub u64);

#[derive(Debug)]
pub struct Track {
    pub id: TrackId,
    pub sample_rate: f64,
    pub grid: Option<BeatGrid>,
    /// None, in an outline.
    frames: Box<[Frame]>,
    length: usize,
}

/// The same track, whether or not its sound is there.
impl PartialEq for Track {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Track {
    pub fn new(
        id: TrackId,
        sample_rate: f64,
        frames: impl Into<Box<[Frame]>>,
        grid: Option<BeatGrid>,
    ) -> Self {
        let frames = frames.into();
        Self {
            id,
            sample_rate,
            grid,
            length: frames.len(),
            frames,
        }
    }

    /// The same track without its sound, which is nearly all of its size. It is enough to know where
    /// playing it leads.
    pub fn outline(&self) -> Self {
        Self::remembered(self.id, self.sample_rate, self.length, self.grid.clone())
    }

    /// An outline of what is known from before.
    pub fn remembered(
        id: TrackId,
        sample_rate: f64,
        length: usize,
        grid: Option<BeatGrid>,
    ) -> Self {
        Self {
            id,
            sample_rate,
            grid,
            length,
            frames: Box::default(),
        }
    }

    /// All of its sound.
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    pub fn is_outline(&self) -> bool {
        self.frames.len() < self.length
    }

    pub fn len(&self) -> f64 {
        self.length as f64
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// The place near `to` from which the track sounds most as it does from `from`, for `length`
    /// frames. Changing from one to the other is then hard to hear. If something is struck just
    /// after, that hides the change, and being on time matters more.
    pub(crate) fn most_alike(&self, from: f64, to: f64, length: f64) -> f64 {
        /// Enough to tell the shape of a wave.
        const STRIDE: usize = 4;
        /// How much more alike somewhere has to be to be worth going `reach` away for.
        const FAR: f32 = 0.3;
        let (from, middle) = (libm::floor(from) as i64, libm::floor(to) as i64);
        let at = |index: i64| {
            let index = usize::try_from(index).ok();
            let frame = index.and_then(|index| self.frames.get(index));
            frame.map_or(0.0, |frame| frame[0] + frame[1])
        };
        let energy = |from: i64, length: i64| {
            let frames = (from..from + length).step_by(STRIDE);
            frames.map(|index| at(index) * at(index)).sum::<f32>() / length as f32
        };
        let length = length as i64;
        let is_struck = energy(middle + length, 3 * length) > 2.0 * energy(middle, length);
        let reach = if is_struck {
            length / 20
        } else {
            length * 3 / 5
        };
        let likeness = |offset: i64| {
            let (mut both, mut ours, mut theirs) = (0.0f32, 1e-9f32, 1e-9f32);
            for index in (0..length).step_by(STRIDE) {
                let (a, b) = (at(from + index), at(middle + offset + index));
                both += a * b;
                ours += a * a;
                theirs += b * b;
            }
            let far = offset as f32 / reach as f32;
            both / libm::sqrtf(ours * theirs) - FAR * far * far
        };
        let best = |offsets: &mut dyn Iterator<Item = i64>| {
            offsets
                .map(|offset| (offset, likeness(offset)))
                .max_by(|(_, a), (_, b)| a.total_cmp(b))
                .map_or(0, |(offset, _)| offset)
        };
        let stride = STRIDE as i64;
        let near = best(&mut (-reach..=reach).step_by(STRIDE));
        to + best(&mut (near - stride + 1..near + stride)) as f64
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
pub struct BeatGrid {
    beats: Box<[f64]>,
    /// How many frames a beat lasts, on average.
    period: f64,
}

impl BeatGrid {
    /// `None` unless there are at least two strictly increasing, finite beats.
    pub fn new(beats: impl Into<Box<[f64]>>) -> Option<Self> {
        let beats = beats.into();
        let valid = beats.len() >= 2
            && beats.iter().all(|beat| beat.is_finite())
            && beats.windows(2).all(|pair| pair[0] < pair[1]);
        valid.then(|| Self {
            period: (beats[beats.len() - 1] - beats[0]) / (beats.len() - 1) as f64,
            beats,
        })
    }

    pub fn beats(&self) -> &[f64] {
        &self.beats
    }

    /// The fractional beat at a source frame, extrapolating past either end.
    pub fn beat_at(&self, frame: f64) -> f64 {
        let beats = &self.beats;
        let last = beats.len() - 2;
        // They are nearly always evenly spaced, and then there is no need to search.
        let guess = (((frame - beats[0]) / self.period) as usize).min(last);
        let index = match beats[guess] <= frame && frame < beats[guess + 1] {
            true => guess,
            false => {
                let after = beats.partition_point(|&beat| beat <= frame);
                after.saturating_sub(1).min(last)
            }
        };
        let (start, end) = (beats[index], beats[index + 1]);
        index as f64 + (frame - start) / (end - start)
    }

    pub fn frame_at(&self, beat: f64) -> f64 {
        let index = libm::floor(beat).clamp(0.0, (self.beats.len() - 2) as f64) as usize;
        let (start, end) = (self.beats[index], self.beats[index + 1]);
        start + (beat - index as f64) * (end - start)
    }

    pub fn bpm(&self, sample_rate: f64) -> f64 {
        60.0 * sample_rate / self.period
    }
}
