use crate::{Pace, dsp::EASE_SECONDS, range};

/// Change over `EASE_SECONDS`: the slider's full range.
const EASE: f64 = 0.2;

/// How fast a deck plays relative to its recording.
#[derive(Clone, Copy, Debug)]
pub struct Tempo {
    pub now: f64,
    /// Target, and seconds left to reach it. Sync may override `now` meanwhile, but it still
    /// arrives on time.
    goal: Option<(f64, f64)>,
    is_held: bool,
}

impl Tempo {
    pub const fn new() -> Self {
        Self {
            now: 1.0,
            goal: None,
            is_held: false,
        }
    }

    /// Sets it at once, cancelling any move.
    pub fn set(&mut self, tempo: f64) {
        self.now = tempo;
        self.goal = None;
    }

    /// `beat` is its length in seconds, for paces given in beats.
    pub fn go(&mut self, tempo: f64, pace: Pace, beat: f64) {
        let goal = tempo.clamp(*range::TEMPO.start(), *range::TEMPO.end());
        if pace == Pace::AT_ONCE {
            return self.set(goal);
        }
        let ease = || (goal - self.now).abs() / EASE * EASE_SECONDS;
        self.goal = Some((goal, pace.seconds(beat).unwrap_or_else(ease)));
        self.is_held = false;
    }

    /// The target, and the pace needed from here.
    pub fn going(&self) -> Option<(f64, Pace)> {
        self.goal.map(|(goal, left)| (goal, Pace::Seconds(left)))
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
        let Some((goal, left)) = self.goal.filter(|_| !self.is_held) else {
            return;
        };
        if left <= seconds {
            return self.set(goal);
        }
        self.now += (goal - self.now) * seconds / left;
        self.goal = Some((goal, left - seconds));
    }
}
