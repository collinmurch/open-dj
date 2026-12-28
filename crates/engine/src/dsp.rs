use crate::{Band, Frame, range};
use alloc::{boxed::Box, vec};
use core::{f32::consts::PI, ops::RangeInclusive};

const SMOOTHING_SECONDS: f32 = 0.005;
const SETTLED: f32 = 1e-5;
/// Time to ease a control across its full range.
pub const EASE_SECONDS: f64 = 0.5;

pub fn db_to_gain(db: f32) -> f32 {
    libm::powf(10.0, db / 20.0)
}

/// A value that glides to its target at a rate independent of block size.
#[derive(Clone, Copy, Debug)]
pub struct Smooth {
    current: f32,
    pub target: f32,
}

impl Smooth {
    pub fn new(value: f32) -> Self {
        Self {
            current: value,
            target: value,
        }
    }

    pub fn coefficient(sample_rate: f64, frames: usize) -> f32 {
        1.0 - libm::expf(-(frames as f32) / (SMOOTHING_SECONDS * sample_rate as f32))
    }

    pub fn set(&mut self, value: f32) {
        *self = Self::new(value);
    }

    pub fn current(&self) -> f32 {
        self.current
    }

    pub fn is_settled(&self) -> bool {
        self.current == self.target
    }

    pub fn step(&mut self, coefficient: f32) -> f32 {
        self.current += (self.target - self.current) * coefficient;
        if (self.target - self.current).abs() < SETTLED {
            self.current = self.target;
        }
        self.current
    }
}

/// A control's setting, which can change at once or ease to a target.
#[derive(Clone, Debug)]
pub struct Dial {
    range: RangeInclusive<f32>,
    pub value: f32,
    goal: f32,
    /// Change per second. `None` eases over `EASE_SECONDS`.
    speed: Option<f32>,
    is_held: bool,
}

impl Dial {
    pub fn new(value: f32, range: RangeInclusive<f32>) -> Self {
        Self {
            range,
            value,
            goal: value,
            speed: None,
            is_held: false,
        }
    }

    /// Heads for `goal`, arriving in `seconds`, or at the default pace.
    pub fn go(&mut self, goal: f32, seconds: Option<f64>) {
        let goal = goal.clamp(*self.range.start(), *self.range.end());
        if seconds == Some(0.0) {
            self.value = goal;
        }
        self.is_held = false;
        self.goal = goal;
        self.speed = seconds.map(|seconds| (goal - self.value).abs() / seconds.max(1e-3) as f32);
    }

    pub fn is_like(&self, other: &Self) -> bool {
        let most = 1e-3 * (self.range.end() - self.range.start());
        let apart = (self.value - other.value).abs();
        apart.max((self.goal - other.goal).abs()) <= most
    }

    pub fn settle(&mut self) {
        self.goal = self.value;
    }

    /// Pauses or resumes a move. Skips those at the default pace, which are made by hand and soon
    /// over.
    pub fn hold(&mut self, is_held: bool) {
        self.is_held = is_held && self.speed.is_some();
    }

    pub fn is_easing(&self) -> bool {
        self.value != self.goal && !self.is_held
    }

    pub fn advance(&mut self, seconds: f64) {
        if !self.is_easing() {
            return;
        }
        let left = self.goal - self.value;
        // The default pace starts at once and arrives gently, within `EASE_SECONDS` from any
        // distance.
        let speed = self.speed.unwrap_or_else(|| {
            let range = self.range.end() - self.range.start();
            (0.3 * range + 3.0 * left.abs()) / EASE_SECONDS as f32
        });
        let step = speed * seconds as f32;
        self.value = if left.abs() <= step {
            self.goal
        } else {
            self.value + step.copysign(left)
        };
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    state: [[f32; 2]; 2],
}

impl Biquad {
    /// Audio EQ Cookbook shelves and peak.
    fn tune(&mut self, band: Band, db: f32, sample_rate: f32) {
        let (frequency, q) = match band {
            Band::Low => (250.0, 0.707),
            Band::Mid => (1_000.0, 0.707),
            Band::High => (3_000.0, 0.707),
        };
        let gain = libm::powf(10.0, db / 40.0);
        let omega = 2.0 * PI * frequency / sample_rate;
        let (sin, cos) = (libm::sinf(omega), libm::cosf(omega));
        let alpha = sin / (2.0 * q);
        let (b, a) = match band {
            Band::Mid => (
                [1.0 + alpha * gain, -2.0 * cos, 1.0 - alpha * gain],
                [1.0 + alpha / gain, -2.0 * cos, 1.0 - alpha / gain],
            ),
            Band::Low | Band::High => {
                let sign = if band == Band::Low { 1.0 } else { -1.0 };
                let (up, down) = (gain + 1.0, gain - 1.0);
                let slope = 2.0 * libm::sqrtf(gain) * alpha;
                (
                    [
                        gain * (up - sign * down * cos + slope),
                        sign * 2.0 * gain * (down - sign * up * cos),
                        gain * (up - sign * down * cos - slope),
                    ],
                    [
                        up + sign * down * cos + slope,
                        -sign * 2.0 * (down + sign * up * cos),
                        up + sign * down * cos - slope,
                    ],
                )
            }
        };
        self.b = b.map(|value| value / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    /// Audio EQ Cookbook low-pass or high-pass.
    fn cut(&mut self, frequency: f32, keep_lows: bool, sample_rate: f32) {
        const Q: f32 = 0.9;
        let omega = 2.0 * PI * (frequency / sample_rate).min(0.45);
        let (sin, cos) = (libm::sinf(omega), libm::cosf(omega));
        let alpha = sin / (2.0 * Q);
        let edge = if keep_lows { 1.0 - cos } else { -1.0 - cos };
        let scale = 1.0 / (1.0 + alpha);
        let side = edge.abs() / 2.0;
        self.b = [side, edge, side].map(|value| value * scale);
        self.a = [-2.0 * cos * scale, (1.0 - alpha) * scale];
    }

    fn run(&mut self, input: Frame) -> Frame {
        let mut output = input;
        for (sample, state) in output.iter_mut().zip(&mut self.state) {
            let x = *sample;
            let y = self.b[0] * x + state[0];
            state[0] = self.b[1] * x - self.a[0] * y + state[1];
            state[1] = self.b[2] * x - self.a[1] * y;
            *sample = y;
        }
        output
    }
}

#[derive(Clone, Debug)]
pub struct Eq {
    sample_rate: f32,
    dials: [Dial; 3],
    bands: [(Smooth, Biquad); 3],
}

impl Eq {
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = sample_rate as f32;
        Self {
            sample_rate,
            dials: Band::ALL.map(|_| Dial::new(0.0, range::EQ_DB)),
            bands: Band::ALL.map(|band| {
                let mut filter = Biquad::default();
                filter.tune(band, 0.0, sample_rate);
                (Smooth::new(0.0), filter)
            }),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate as f32;
        for (band, (db, filter)) in Band::ALL.into_iter().zip(&mut self.bands) {
            filter.tune(band, db.current(), self.sample_rate);
        }
    }

    pub fn go(&mut self, band: Band, db: f32, seconds: Option<f64>) {
        self.dials[band as usize].go(db, seconds);
    }

    pub fn is_like(&self, other: &Self) -> bool {
        let mut dials = self.dials.iter().zip(&other.dials);
        dials.all(|(dial, other)| dial.is_like(other))
    }

    /// Copies `other`'s knobs, including moves in progress.
    pub fn put_like(&mut self, other: &Self) {
        self.dials.clone_from(&other.dials);
    }

    pub fn settle(&mut self) {
        self.dials.iter_mut().for_each(Dial::settle);
    }

    pub fn hold(&mut self, is_held: bool) {
        self.dials.iter_mut().for_each(|dial| dial.hold(is_held));
    }

    pub fn is_easing(&self) -> bool {
        self.dials.iter().any(Dial::is_easing)
    }

    pub fn settings(&self) -> [f32; 3] {
        self.dials.each_ref().map(|dial| dial.value)
    }

    pub fn advance(&mut self, seconds: f64) {
        self.dials.iter_mut().for_each(|dial| dial.advance(seconds));
    }

    /// Retunes filters that are still gliding. Call once per chunk.
    pub fn glide(&mut self, frames: usize) {
        let rate = f64::from(self.sample_rate);
        for ((band, (db, filter)), dial) in
            Band::ALL.into_iter().zip(&mut self.bands).zip(&self.dials)
        {
            db.target = dial.value;
            if !db.is_settled() {
                let db = db.step(Smooth::coefficient(rate, frames));
                filter.tune(band, db, self.sample_rate);
            }
        }
    }

    pub fn run(&mut self, frame: Frame) -> Frame {
        self.bands
            .iter_mut()
            .fold(frame, |frame, (_, filter)| filter.run(frame))
    }
}

/// Repeats the last beat, quieter each time.
#[derive(Clone, Debug)]
pub struct Echo {
    sample_rate: f64,
    pub dial: Dial,
    amount: Smooth,
    /// Always recording, so that turning it up repeats what was just heard.
    memory: Box<[Frame]>,
    at: usize,
    /// Delay in frames.
    length: usize,
}

impl Echo {
    /// Longer than any beat at usual sample rates.
    const MOST: usize = 1 << 17;

    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            dial: Dial::new(0.0, range::ECHO),
            amount: Smooth::new(0.0),
            memory: vec![Frame::default(); Self::MOST].into(),
            at: 0,
            length: 1,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate;
    }

    /// Clears the memory. Without `has_room`, frees it too.
    pub fn empty(&mut self, has_room: bool) {
        let length = if has_room { Self::MOST } else { 0 };
        self.memory = vec![Frame::default(); length].into();
    }

    /// Decay over `frames`, as a power of e. `None` while off.
    pub fn fades(&self, frames: usize) -> Option<f32> {
        let repeats = frames as f32 / self.length as f32;
        (self.dial.value > 0.0).then(|| -libm::logf(self.dial.value) * repeats)
    }

    /// Follows the knob. Call once per chunk. `beat`, in seconds, is only read while the echo is
    /// silent, since a new track may change it before the last repeat.
    pub fn glide(&mut self, beat: f64) {
        if self.amount.current() == 0.0 {
            let length = libm::round(beat * self.sample_rate) as usize;
            self.length = length.clamp(1, Self::MOST);
        }
        self.amount.target = self.dial.value;
    }

    /// For a chunk that is not heard.
    pub fn pass(&mut self) {
        self.amount = Smooth::new(self.dial.value);
    }

    pub fn run(&mut self, frame: Frame, coefficient: f32) -> Frame {
        let amount = self.amount.step(coefficient);
        let mut remembered = frame;
        let mut output = frame;
        if amount > 0.0 {
            let before = self.memory[(self.at + Self::MOST - self.length) % Self::MOST];
            for ch in 0..2 {
                output[ch] += before[ch] * amount;
                // Never louder than the input, however long it repeats.
                remembered[ch] += (before[ch] - frame[ch]) * amount;
            }
        }
        self.memory[self.at] = remembered;
        self.at = (self.at + 1) % Self::MOST;
        output
    }
}

/// One knob that removes highs one way, and lows the other.
#[derive(Clone, Debug)]
pub struct Filter {
    sample_rate: f32,
    pub dial: Dial,
    amount: Smooth,
    /// In series, for a steeper cut.
    stages: [Biquad; 2],
}

impl Filter {
    /// Fades in over this much of the knob, so that crossing the middle is silent.
    const FADE: f32 = 0.05;

    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate: sample_rate as f32,
            dial: Dial::new(0.0, range::FILTER),
            amount: Smooth::new(0.0),
            stages: [Biquad::default(); 2],
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate as f32;
        self.tune();
    }

    fn tune(&mut self) {
        let amount = self.amount.current();
        let keep_lows = amount < 0.0;
        let (open, closed) = if keep_lows {
            (20_000.0, 60.0)
        } else {
            (20.0, 10_000.0)
        };
        let frequency = open * libm::powf(closed / open, amount.abs());
        for stage in &mut self.stages {
            stage.cut(frequency, keep_lows, self.sample_rate);
        }
    }

    /// Follows the knob. Call once per chunk.
    pub fn glide(&mut self, frames: usize) {
        let rate = f64::from(self.sample_rate);
        self.amount.target = self.dial.value;
        if !self.amount.is_settled() {
            self.amount.step(Smooth::coefficient(rate, frames));
            self.tune();
        }
    }

    pub fn run(&mut self, frame: Frame) -> Frame {
        let wet = (self.amount.current().abs() / Self::FADE).min(1.0);
        if wet == 0.0 {
            self.stages = [Biquad::default(); 2];
            return frame;
        }
        let cut = self
            .stages
            .iter_mut()
            .fold(frame, |frame, stage| stage.run(frame));
        core::array::from_fn(|ch| frame[ch] + (cut[ch] - frame[ch]) * wet)
    }
}
