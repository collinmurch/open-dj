use crate::{Band, Frame, range};
use core::{f32::consts::PI, ops::RangeInclusive};

const SMOOTHING_SECONDS: f32 = 0.005;
const SETTLED: f32 = 1e-5;
/// How long easing a control takes from one end to the other.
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

/// A control's setting, which can move at once or ease to where it is going.
#[derive(Clone, Copy, Debug)]
pub struct Dial {
    pub value: f32,
    goal: f32,
}

impl Dial {
    pub fn new(value: f32) -> Self {
        Self { value, goal: value }
    }

    pub fn set(&mut self, value: f32) {
        *self = Self::new(value);
    }

    pub fn ease(&mut self, goal: f32) {
        self.goal = goal;
    }

    pub fn is_easing(&self) -> bool {
        self.value != self.goal
    }

    pub fn advance(&mut self, seconds: f64, range: RangeInclusive<f32>) {
        let step = (range.end() - range.start()) * (seconds / EASE_SECONDS) as f32;
        let left = self.goal - self.value;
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

#[derive(Debug)]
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
            dials: [Dial::new(0.0); 3],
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

    pub fn set(&mut self, band: Band, db: f32) {
        self.dials[band as usize].set(db.clamp(*range::EQ_DB.start(), *range::EQ_DB.end()));
    }

    pub fn ease(&mut self, band: Band, db: f32) {
        self.dials[band as usize].ease(db.clamp(*range::EQ_DB.start(), *range::EQ_DB.end()));
    }

    pub fn is_easing(&self) -> bool {
        self.dials.iter().any(Dial::is_easing)
    }

    pub fn settings(&self) -> [f32; 3] {
        self.dials.map(|dial| dial.value)
    }

    /// Retunes filters that are still gliding. Call once per chunk.
    pub fn glide(&mut self, frames: usize) {
        let rate = f64::from(self.sample_rate);
        let coefficient = Smooth::coefficient(rate, frames);
        for ((band, (db, filter)), dial) in Band::ALL
            .into_iter()
            .zip(&mut self.bands)
            .zip(&mut self.dials)
        {
            dial.advance(frames as f64 / rate, range::EQ_DB);
            db.target = dial.value;
            if !db.is_settled() {
                filter.tune(band, db.step(coefficient), self.sample_rate);
            }
        }
    }

    pub fn run(&mut self, frame: Frame) -> Frame {
        self.bands
            .iter_mut()
            .fold(frame, |frame, (_, filter)| filter.run(frame))
    }
}
