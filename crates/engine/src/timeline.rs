use crate::{Engine, Moment, Step, mixer::CHUNK};
use alloc::vec::Vec;
use core::mem;

/// Long enough for filters to be as they would have been, and an echo to have a beat to repeat.
const HEARD_SECONDS: f64 = 1.0;
/// Longer than any song, so what is still waited for will not come.
const LONGEST_WAIT_SECONDS: f64 = 3_600.0;
/// How much an echo fades, as a power of e, before it is too faint to matter.
const FAINT: f32 = 7.0;
/// In how many stages that is counted.
const STAGES: usize = 4;
/// However long a mix is, it has no more marks than this, only further apart.
const MOST_MARKS: usize = 128;

/// What going through a mix once teaches: when everything in it happens, and the way to any place in
/// it, which is short, as there are marks to set out from.
///
/// Not for the thread that plays sound: all of this allocates, and takes a while.
#[derive(Debug)]
pub struct Timeline {
    sample_rate: f64,
    /// The chunk in which each step is performed, up to the last that is.
    performed: Vec<u32>,
    /// The steps that wait for a place in a song, and how many beats into the mix they are over.
    places: Vec<(u32, f32)>,
    /// From each of these chunks on, the one since when an echo may be of what was heard. `None`
    /// while there is no echo.
    echoes: Vec<(usize, Option<usize>)>,
    /// Outlines of the engine, every so many chunks from the start.
    marks: Vec<Engine>,
    spacing: usize,
}

/// The way to a place in a mix.
#[derive(Debug)]
pub struct Way {
    mark: usize,
    /// How many steps were performed by the mark. Of these, only the last track on each deck matters.
    pub from: usize,
    /// How many have been by the end.
    pub performed: usize,
    /// How far into the mix that is.
    pub seconds: f64,
    /// The first chunk that needs sound.
    heard: usize,
    end: usize,
}

impl Timeline {
    pub fn new(sample_rate: f64, steps: &[Step]) -> Self {
        let mut timeline = Self {
            sample_rate,
            performed: Vec::with_capacity(steps.len()),
            places: Vec::new(),
            echoes: Vec::new(),
            marks: Vec::new(),
            spacing: sample_rate as usize / CHUNK,
        };
        let longest = timeline.chunks(LONGEST_WAIT_SECONDS);
        let mut engine = Engine::new(sample_rate).outline();
        let mut later = steps.iter().cloned();
        // When each of the last stages began, and how far the one under way has got.
        let (mut stages, mut faded) = ([0; STAGES + 1], 0.0);
        let mut beats = 0.0;
        for chunk in 0.. {
            engine.score.fill(&mut later);
            engine.perform();
            if chunk % timeline.spacing == 0 {
                timeline.mark(&engine);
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
            if timeline.echoes.last().and_then(|(_, echo)| *echo) != echo {
                timeline.echoes.push((chunk, echo));
            }
            let performed = engine.score.performed as usize;
            let before = timeline.performed.len();
            for (step, done) in (before..).zip(&steps[before..performed]) {
                if matches!(done, Step::Wait(Moment::Reaches(..))) {
                    timeline.places.push((step as u32, beats as f32));
                }
            }
            timeline.performed.resize(performed, chunk as u32);
            let last = timeline.performed.last().map_or(0, |last| *last as usize);
            if performed == steps.len() || chunk - last > longest {
                break;
            }
            engine.advance(false);
            beats += timeline.seconds(1) / engine.beat();
        }
        timeline.marks.shrink_to_fit();
        timeline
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

    /// How many seconds in a step is performed. `None` if it never is.
    pub fn time(&self, step: usize) -> Option<f64> {
        let chunk = *self.performed.get(step)?;
        Some(self.seconds(chunk as usize))
    }

    /// How many beats into the mix a step is over that waits for a place in a song. `None` for any other,
    /// and if that never comes.
    pub fn beats_until(&self, step: usize) -> Option<f64> {
        let found = self
            .places
            .binary_search_by_key(&step, |(step, _)| *step as usize);
        Some(f64::from(self.places[found.ok()?].1))
    }

    /// The way to `lead` seconds before the first `count` steps have been performed. `None` if they
    /// never are.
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

    /// An engine that is there, and has the rest of `steps` still to do, as many as a score holds.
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
