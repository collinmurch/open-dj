use crate::{Pace, dsp::EASE_SECONDS, range};

/// How far it eases in `EASE_SECONDS`: from one end of its slider to the other.
const EASE: f64 = 0.2;

/// How fast a deck plays, against how its track was recorded.
#[derive(Clone, Copy, Debug)]
pub struct Tempo {
    pub now: f64,
    /// Where it is going, and how many seconds that still takes. Sync may put `now` elsewhere meanwhile,
    /// but it gets there when it should.
    goal: Option<(f64, f64)>,
    /// Paused on its way there.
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
        let ease = || (goal - self.now).abs() / EASE * EASE_SECONDS;
        self.goal = Some((goal, pace.seconds(beat).unwrap_or_else(ease)));
        self.is_held = false;
    }

    /// Where it is going, and at which pace from here.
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
