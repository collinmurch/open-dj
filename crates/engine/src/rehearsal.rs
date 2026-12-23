use crate::{Engine, Step, mixer::CHUNK};
use alloc::vec::Vec;

/// Long enough for filters to be as they would have been, and an echo to have a beat to repeat.
const HEARD_SECONDS: f64 = 4.0;
/// Longer than any song, so what is still waited for will not come.
const LONGEST_WAIT_SECONDS: f64 = 3_600.0;

impl Engine {
    /// An engine that is `lead` seconds from having performed the first `count` of `steps`, and has
    /// the next still to do, as many as a score holds. Only what came before decides where a mix
    /// has got to, so going through it is the way to any place in it. It is quick, as only the last
    /// few seconds need any sound. `None` if it never gets there.
    ///
    /// Not for the thread that plays sound: it allocates, and takes a while.
    pub fn rehearse(sample_rate: f64, steps: &[Step], count: usize, lead: f64) -> Option<Self> {
        let chunks = |seconds: f64| (seconds * sample_rate) as usize / CHUNK;

        // For every chunk, the last without an echo, which may be of something heard long before.
        let mut dry = Vec::new();
        Self::new(sample_rate).go_through(steps, |engine, chunk| {
            let last = dry.last().copied().unwrap_or(0);
            dry.push(if engine.is_echoing() { last } else { chunk });
            (engine.score.performed < count as u64).then_some(false)
        })?;
        let end = (dry.len() - 1).saturating_sub(chunks(lead));
        let heard = dry[end].saturating_sub(chunks(HEARD_SECONDS));
        let mut engine = Self::new(sample_rate);
        engine.go_through(steps, |_, chunk| (chunk < end).then_some(chunk >= heard))?;
        Some(engine)
    }

    /// How many seconds in each of `steps` is performed, up to the last that is.
    ///
    /// Not for the thread that plays sound either.
    pub fn times(sample_rate: f64, steps: &[Step]) -> Vec<f64> {
        let mut times = Vec::with_capacity(steps.len());
        Self::new(sample_rate).go_through(steps, |engine, chunk| {
            let now = (chunk * CHUNK) as f64 / sample_rate;
            times.resize(engine.score.performed as usize, now);
            (times.len() < steps.len()).then_some(false)
        });
        times
    }

    /// Asks before every chunk whether it is to be heard, until told `None`. Returns `None` if it
    /// waits for what will not come.
    fn go_through(
        &mut self,
        steps: &[Step],
        mut is_heard: impl FnMut(&Self, usize) -> Option<bool>,
    ) -> Option<()> {
        let longest = (LONGEST_WAIT_SECONDS * self.sample_rate()) as usize / CHUNK;
        let mut steps = steps.iter();
        let (mut performed, mut since) = (0, 0);
        for chunk in 0.. {
            while !self.score.is_full()
                && let Some(step) = steps.next()
            {
                self.score.add(step.clone());
            }
            self.perform();
            let Some(is_heard) = is_heard(self, chunk) else {
                break;
            };
            if self.score.performed > performed {
                (performed, since) = (self.score.performed, chunk);
            }
            if chunk - since > longest {
                return None;
            }
            self.advance(is_heard);
        }
        Some(())
    }
}
