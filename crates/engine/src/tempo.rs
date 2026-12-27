use crate::{Pace, dsp::EASE_SECONDS, range};

/// How far it eases in `EASE_SECONDS`: from one end of its slider to the other.
const EASE: f64 = 0.2;

/// How fast a deck plays, against how its track was recorded.
#[derive(Clone, Copy, Debug)]
pub struct Tempo {
    pub now: f64,
    goal: Option<f64>,
    /// Paused on its way there.
    is_held: bool,
    /// How far it goes in a second.
    speed: f64,
}

impl Tempo {
    pub const fn new() -> Self {
        Self {
            now: 1.0,
            goal: None,
            is_held: false,
            speed: 0.0,
        }
    }

    /// At once, wherever it was going.
    pub fn set(&mut self, tempo: f64) {
        self.now = tempo;
        self.goal = None;
    }

    /// `beat` is how many seconds one lasts, for a pace measured in them.
    pub fn go(&mut self, tempo: f64, pace: Pace, beat: f64) {
        let goal = tempo.clamp(*range::TEMPO.start(), *range::TEMPO.end());
        if pace == Pace::AT_ONCE {
            return self.set(goal);
        }
        self.speed = match pace.seconds(beat) {
            Some(seconds) => (goal - self.now).abs() / seconds.max(1e-3),
            None => EASE / EASE_SECONDS,
        };
        self.goal = Some(goal);
        self.is_held = false;
    }

    pub fn settle(&mut self) {
        self.goal = None;
    }

    pub fn hold(&mut self, is_held: bool) {
        self.is_held = is_held;
    }

    pub fn is_easing(&self) -> bool {
        self.goal.is_some() && !self.is_held
    }

    pub fn advance(&mut self, seconds: f64) {
        if let Some(goal) = self.goal
            && !self.is_held
        {
            let step = self.speed * seconds;
            self.now += (goal - self.now).clamp(-step, step);
            self.goal.take_if(|goal| *goal == self.now);
        }
    }
}
