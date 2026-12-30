use crate::{Engine, Step, mixer::CHUNK};
use alloc::vec::Vec;
use core::mem;

/// Enough run-up for filters to settle, and an echo to have a beat to repeat.
const HEARD_SECONDS: f64 = 1.0;
/// Longer than any song, so anything still waited for will never come.
const LONGEST_WAIT_SECONDS: f64 = 3_600.0;
/// Decay, as a power of e, after which an echo is inaudible.
const FAINT: f32 = 7.0;
/// Stages used to count that decay.
const STAGES: usize = 4;
/// The most marks for a mix of any length. Longer mixes space them further apart.
const MOST_MARKS: usize = 128;

/// One pass through a mix: when each step happens, and marks from which any place can be reached
/// quickly.
///
/// Slow, and allocates: keep it off the audio thread.
#[derive(Debug)]
pub struct Timeline {
    sample_rate: f64,
    /// The chunk in which each step is performed, for those that ever are.
    performed: Vec<u32>,
    /// From each chunk on, the earliest chunk that an echo may still repeat. `None` without echo.
    echoes: Vec<(usize, Option<usize>)>,
    /// Engine outlines, every `spacing` chunks.
    marks: Vec<Engine>,
    spacing: usize,
}

#[derive(Debug)]
pub struct Way {
    mark: usize,
    /// Steps performed by the mark. Of these, only the last track on each deck matters.
    pub from: usize,
    /// Steps performed by the end.
    pub performed: usize,
    /// How far into the mix the end is.
    pub seconds: f64,
    /// The first chunk that needs sound.
    heard: usize,
    end: usize,
}

impl Timeline {
    pub fn new(sample_rate: f64, steps: &[Step]) -> Self {
        let timeline = Self {
            sample_rate,
            performed: Vec::with_capacity(steps.len()),
            echoes: Vec::new(),
            marks: Vec::new(),
            spacing: sample_rate as usize / CHUNK,
        };
        timeline.finish(Engine::new(sample_rate).outline(), steps, 0)
    }

    /// Reuse the prefix before an edit. The first `unchanged` steps, including the
    /// tracks they load, must be the same as in the original mix.
    pub fn revised(&self, sample_rate: f64, steps: &[Step], unchanged: usize) -> Self {
        let last = unchanged.min(steps.len()).min(self.performed.len());
        if sample_rate != self.sample_rate || last == 0 {
            return Self::new(sample_rate, steps);
        }
        // Resume inside an unchanged wait, with no echo history to reconstruct.
        let end = self.performed[last - 1] as usize;
        let mark = (1..self.marks.len()).rev().find(|&index| {
            let chunk = index * self.spacing;
            let engine = &self.marks[index];
            chunk < end
                && engine.echo_fades().is_none()
                && self.performed.binary_search(&(chunk as u32)).is_err()
        });
        let Some(mark) = mark else {
            return Self::new(sample_rate, steps);
        };
        let start = mark * self.spacing;
        let count = self.marks[mark].score.performed as usize;
        let engine = self.marks[mark].resume(&steps[..count]);
        let changes = self.echoes.partition_point(|(chunk, _)| *chunk < start);
        let prefix = Self {
            sample_rate,
            performed: self.performed[..count].to_vec(),
            echoes: self.echoes[..changes].to_vec(),
            marks: self.marks[..mark].to_vec(),
            spacing: self.spacing,
        };
        prefix.finish(engine, steps, start)
    }

    fn finish(mut self, mut engine: Engine, steps: &[Step], start: usize) -> Self {
        let longest = self.chunks(LONGEST_WAIT_SECONDS);

        let mut later = steps[engine.score.performed as usize..].iter().cloned();
        // When each recent stage began, and the decay within the current one.
        let (mut stages, mut faded) = ([start; STAGES + 1], 0.0);
        for chunk in start.. {
            engine.score.fill(&mut later);
            engine.perform();
            if chunk % self.spacing == 0 {
                self.mark(&engine);
            }
            let echo = engine.echo_fades().map(|fades| {
                faded += fades;
                if faded > FAINT / STAGES as f32 {
                    stages.rotate_left(1);
                    (stages[STAGES], faded) = (chunk, 0.0);
                }
                stages[0]
            });
            if echo.is_none() {
                (stages, faded) = ([chunk; STAGES + 1], 0.0);
            }
            if self.echoes.last().and_then(|(_, echo)| *echo) != echo {
                self.echoes.push((chunk, echo));
            }
            let performed = engine.score.performed as usize;
            self.performed.resize(performed, chunk as u32);
            let last = self.performed.last().map_or(0, |last| *last as usize);
            if performed == steps.len() || chunk - last > longest {
                break;
            }
            engine.advance(false);
        }
        self.marks.shrink_to_fit();
        self
    }

    fn mark(&mut self, engine: &Engine) {
        if self.marks.len() == MOST_MARKS {
            self.marks = mem::take(&mut self.marks).into_iter().step_by(2).collect();
            self.spacing *= 2;
        }
        self.marks.push(engine.outline());
    }

    fn chunks(&self, seconds: f64) -> usize {
        (seconds * self.sample_rate) as usize / CHUNK
    }

    fn seconds(&self, chunk: usize) -> f64 {
        (chunk * CHUNK) as f64 / self.sample_rate
    }

    /// When a step is performed, in seconds. `None` if never.
    pub fn time(&self, step: usize) -> Option<f64> {
        let chunk = *self.performed.get(step)?;
        Some(self.seconds(chunk as usize))
    }

    /// The way to `lead` seconds before the first `count` steps are done. `None` if they never are.
    pub fn way(&self, count: usize, lead: f64) -> Option<Way> {
        let done = match count {
            0 => 0,
            _ => *self.performed.get(count - 1)? as usize,
        };
        let end = done.saturating_sub(self.chunks(lead));
        let changes = self.echoes.partition_point(|(chunk, _)| *chunk <= end);
        let echo = self.echoes[..changes].last().and_then(|(_, echo)| *echo);
        let heard = echo
            .unwrap_or(end)
            .saturating_sub(self.chunks(HEARD_SECONDS));
        let mark = heard / self.spacing;
        Some(Way {
            mark,
            from: self.marks[mark].score.performed as usize,
            performed: self
                .performed
                .partition_point(|chunk| *chunk as usize <= end),
            seconds: self.seconds(end),
            heard,
            end,
        })
    }

    /// An engine at that place, loaded with as many of the remaining `steps` as a score holds.
    pub fn go(&self, way: &Way, steps: &[Step]) -> Engine {
        let (before, later) = steps.split_at(way.from);
        let mut engine = self.marks[way.mark].filled_in(before);
        let mut later = later.iter().cloned();
        for chunk in way.mark * self.spacing.. {
            engine.score.fill(&mut later);
            engine.perform();
            if chunk == way.end {
                break;
            }
            engine.advance(chunk >= way.heard);
        }
        engine.keep_as_written();
        engine
    }
}
