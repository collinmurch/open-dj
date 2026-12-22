use engine::{Frame, interpolate};
use rtrb::{Consumer, Producer, RingBuffer};

/// How much sound should be left in the bridge after each `pull`, to ride out uneven callbacks.
const RESERVE_SECONDS: f64 = 0.025;
/// Room for that and for devices that take a lot at once, as wireless ones do.
const CAPACITY_SECONDS: f64 = 1.0;
/// The most that playback speeds up or slows down to hold that depth. Inaudible as pitch.
const LARGEST_CORRECTION: f64 = 0.004;

/// Carries sound from one device's clock to another's. No two clocks agree, so the receiving
/// side resamples very slightly to neither run dry nor fall behind.
pub fn bridge(from_rate: f64, to_rate: f64) -> (Feed, Drain) {
    let (producer, consumer) = RingBuffer::new((from_rate * CAPACITY_SECONDS) as usize);
    let drain = Drain {
        consumer,
        from_rate,
        ratio: from_rate / to_rate,
        waiting: 0.0,
        history: [Frame::default(); 4],
        phase: 0.0,
        flowing: false,
    };
    (Feed(producer), drain)
}

#[derive(Debug)]
pub struct Feed(Producer<Frame>);

impl Feed {
    /// Discards what does not fit, which happens only when the other device has stopped.
    pub fn push(&mut self, frames: &[Frame]) {
        for &frame in frames {
            if self.0.push(frame).is_err() {
                return;
            }
        }
    }
}

#[derive(Debug)]
pub struct Drain {
    consumer: Consumer<Frame>,
    from_rate: f64,
    ratio: f64,
    /// Frames waiting, averaged over about a second.
    waiting: f64,
    history: [Frame; 4],
    /// How far playback is between the middle two frames of `history`.
    phase: f64,
    flowing: bool,
}

impl Drain {
    /// Fills `out`, with silence until enough sound has arrived.
    pub fn pull(&mut self, out: &mut [Frame]) {
        let depth = self.from_rate * RESERVE_SECONDS + out.len() as f64 * self.ratio;
        let mut slots = self.consumer.slots() as f64;
        if slots > depth * 4.0 {
            for _ in 0..(slots - depth) as usize {
                self.consumer.pop().ok();
            }
            slots = depth;
        }
        if !self.flowing && slots >= depth {
            self.flowing = true;
            self.waiting = slots;
        }
        let block_seconds = out.len() as f64 * self.ratio / self.from_rate;
        self.waiting += (slots - self.waiting) * block_seconds.min(1.0);
        let excess = (self.waiting - depth) / depth;
        let correction = (excess * 0.02).clamp(-LARGEST_CORRECTION, LARGEST_CORRECTION);
        let step = self.ratio * (1.0 + correction);

        for frame in out {
            if !self.flowing {
                *frame = Frame::default();
                continue;
            }
            *frame = interpolate(self.history, self.phase as f32);
            self.phase += step;
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.history.rotate_left(1);
                self.history[3] = self.consumer.pop().unwrap_or_else(|_| {
                    self.flowing = false;
                    Frame::default()
                });
            }
        }
    }
}
