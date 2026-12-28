//! How things move. Input shows at once. Afterwards, a `Glow` fades and a `Glide` travels.

use crate::Control;
use gpui::{App, BackgroundExecutor};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::{Duration, Instant},
};

/// Letting go.
pub const QUICK: Duration = Duration::from_millis(100);
/// Getting somewhere.
pub const SETTLE: Duration = Duration::from_millis(180);
/// Fading slowly enough to be noticed.
pub const LINGER: Duration = Duration::from_millis(300);

/// Fast at first, then gentle.
fn ease_out(along: f32) -> f32 {
    1.0 - (1.0 - along).powi(3)
}

/// How long to rest on a control before its tooltip shows. Long, since hands rest on what they are
/// about to use.
pub const PATIENCE: Duration = Duration::from_millis(1_200);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glow {
    Pointed,
    Pressed,
    /// The mix is moving it.
    Performed,
    Open,
    /// It was louder than it can be.
    Clipped,
    /// A scrollbar whose list is moving.
    Scrolled,
}

impl Glow {
    fn lasts(self) -> Duration {
        match self {
            Self::Pointed | Self::Pressed | Self::Open => QUICK,
            Self::Performed => LINGER,
            // Long enough to look up and see it.
            Self::Clipped => Duration::from_millis(1_500),
            // Long enough to reach for it.
            Self::Scrolled => Duration::from_millis(900),
        }
    }
}

pub struct Motion {
    clock: BackgroundExecutor,
    /// The system's reduced motion setting. Everything then arrives at once.
    is_reduced: bool,
    /// When each glow began to fade. `None` while it is lit.
    glows: RefCell<HashMap<(Control, Glow), Option<Instant>>>,
    is_moving: Cell<bool>,
}

impl Motion {
    pub fn new(cx: &App) -> Self {
        Self {
            clock: cx.background_executor().clone(),
            is_reduced: cx.reduce_motion(),
            glows: RefCell::default(),
            is_moving: Cell::new(false),
        }
    }

    /// Call before drawing.
    pub fn begin(&mut self, cx: &App) {
        self.is_reduced = cx.reduce_motion();
        self.is_moving.set(false);
    }

    /// Whether anything drawn since `begin` is still moving.
    pub fn is_moving(&self) -> bool {
        self.is_moving.get()
    }

    /// Asks for another frame, for something that keeps its own time.
    pub fn keep_moving(&self) {
        self.is_moving.set(true);
    }

    /// Brightness from 0 to 1: full while it `is_lit`, then fading.
    pub fn glow(&self, control: Control, glow: Glow, is_lit: bool) -> f32 {
        let mut glows = self.glows.borrow_mut();
        if is_lit {
            glows.insert((control, glow), None);
            return 1.0;
        }
        let Some(faded) = glows.get_mut(&(control, glow)) else {
            return 0.0;
        };
        let now = self.clock.now();
        let since = now.saturating_duration_since(*faded.get_or_insert(now));
        let along = since.as_secs_f32() / glow.lasts().as_secs_f32();
        if along >= 1.0 || self.is_reduced {
            glows.remove(&(control, glow));
            return 0.0;
        }
        self.is_moving.set(true);
        1.0 - along
    }

    pub fn flash(&self, control: Control, glow: Glow) {
        let now = self.clock.now();
        self.glows.borrow_mut().insert((control, glow), Some(now));
    }
}

/// A number on its way between two values. Sent elsewhere, it continues from where it is.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    from: f32,
    to: f32,
    /// `None` once there.
    since: Option<Instant>,
}

impl Glide {
    pub fn at(place: f32) -> Self {
        Self {
            from: place,
            to: place,
            since: None,
        }
    }

    pub fn goal(&self) -> f32 {
        self.to
    }

    pub fn go(&mut self, to: f32, motion: &Motion) {
        *self = Self {
            from: self.place(motion),
            to,
            since: Some(motion.clock.now()),
        };
    }

    pub fn place(&self, motion: &Motion) -> f32 {
        let Some(since) = self.since else {
            return self.to;
        };
        let since = motion.clock.now().saturating_duration_since(since);
        let along = since.as_secs_f32() / SETTLE.as_secs_f32();
        if along >= 1.0 || motion.is_reduced {
            return self.to;
        }
        motion.is_moving.set(true);
        self.from + (self.to - self.from) * ease_out(along)
    }
}

/// The recent maximum: holds, then drops.
#[derive(Clone, Copy, Debug)]
pub struct Peak {
    level: f32,
    since: Instant,
}

impl Peak {
    pub fn new(motion: &Motion) -> Self {
        Self {
            level: 0.0,
            since: motion.clock.now(),
        }
    }

    pub fn hear(&mut self, level: f32, motion: &Motion) -> f32 {
        const STAYS: f32 = 0.8;
        const DROPS_IN_A_SECOND: f32 = 1.5;
        const UNSEEN: f32 = 1e-3;

        let now = motion.clock.now();
        let since = now.saturating_duration_since(self.since);
        let left = self.level - (since.as_secs_f32() - STAYS).max(0.0) * DROPS_IN_A_SECOND;
        if level >= left || left <= 0.0 {
            (self.level, self.since) = (level, now);
        }
        let mark = left.max(level);
        if mark > level.max(UNSEEN) {
            motion.keep_moving();
        }
        mark
    }
}
