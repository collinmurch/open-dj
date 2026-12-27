use crate::{
    DeckCommand, Frame,
    dsp::{Dial, Echo, Eq, Filter, Smooth, db_to_gain},
    range,
};

/// What the sound of a deck goes through on its way out, and how loud it is by then.
#[derive(Clone, Debug)]
pub struct Channel {
    pub trim_db: Dial,
    trim: Smooth,
    pub eq: Eq,
    pub filter: Filter,
    pub fader: Dial,
    pub echo: Echo,
    level: Smooth,
    monitor: Smooth,
    pub peak: f32,
    sample_rate: f64,
}

impl Channel {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            trim_db: Dial::new(0.0, range::TRIM_DB),
            trim: Smooth::new(1.0),
            eq: Eq::new(sample_rate),
            filter: Filter::new(sample_rate),
            fader: Dial::new(1.0, range::FADER),
            echo: Echo::new(sample_rate),
            level: Smooth::new(1.0),
            monitor: Smooth::new(0.0),
            peak: 0.0,
            sample_rate,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate;
        self.eq.set_sample_rate(sample_rate);
        self.filter.set_sample_rate(sample_rate);
        self.echo.set_sample_rate(sample_rate);
    }

    /// Does what is asked of a deck that is about its channel. `beat` is how many seconds one lasts.
    pub fn apply(&mut self, command: DeckCommand, beat: f64) {
        match command {
            DeckCommand::ToggleMonitor => self.monitor.target = 1.0 - self.monitor.target,
            DeckCommand::TrimDb(db, pace) => self.trim_db.go(db, pace.seconds(beat)),
            DeckCommand::EqDb(band, db, pace) => self.eq.go(band, db, pace.seconds(beat)),
            DeckCommand::Fader(level, pace) => self.fader.go(level, pace.seconds(beat)),
            DeckCommand::Filter(amount, pace) => self.filter.dial.go(amount, pace.seconds(beat)),
            DeckCommand::Echo(amount, pace) => self.echo.dial.go(amount, pace.seconds(beat)),
            _ => {}
        }
    }

    pub fn is_monitored(&self) -> bool {
        self.monitor.target > 0.5
    }

    /// Is heard in the headphones as `other` was, which is up to whoever wears them, not the mix.
    pub fn keep_monitor(&mut self, other: &Self) {
        self.monitor = other.monitor;
    }

    /// Whether every slider is where it is on `other`.
    pub fn is_set_like(&self, other: &Self) -> bool {
        self.trim_db.is_like(&other.trim_db)
            && self.fader.is_like(&other.fader)
            && self.filter.dial.is_like(&other.filter.dial)
            && self.echo.dial.is_like(&other.echo.dial)
            && self.eq.is_like(&other.eq)
    }

    /// Goes to where the sliders of `other` are, and on with them.
    pub fn put_like(&mut self, other: &Self) {
        self.trim_db = other.trim_db.clone();
        self.fader = other.fader.clone();
        self.filter.dial = other.filter.dial.clone();
        self.echo.dial = other.echo.dial.clone();
        self.eq.put_like(&other.eq);
    }

    /// All but those of the EQ, which has its own.
    fn dials(&mut self) -> [&mut Dial; 4] {
        [
            &mut self.trim_db,
            &mut self.fader,
            &mut self.filter.dial,
            &mut self.echo.dial,
        ]
    }

    /// Stops everything that is on its way somewhere.
    pub fn settle(&mut self) {
        self.dials().into_iter().for_each(Dial::settle);
        self.eq.settle();
    }

    pub fn hold(&mut self, is_held: bool) {
        for dial in self.dials() {
            dial.hold(is_held);
        }
        self.eq.hold(is_held);
    }

    pub fn is_easing(&self) -> bool {
        self.eq.is_easing()
            || self.trim_db.is_easing()
            || self.fader.is_easing()
            || self.filter.dial.is_easing()
            || self.echo.dial.is_easing()
    }

    /// Moves every slider that is on its way somewhere.
    pub fn advance(&mut self, seconds: f64, beat: f64) {
        self.eq.advance(seconds);
        for dial in self.dials() {
            dial.advance(seconds);
        }
        self.echo.glide(beat);
    }

    /// Heads for where the sliders are over the next so many frames.
    pub fn glide(&mut self, frames: usize, crossfade: f32) {
        self.eq.glide(frames);
        self.filter.glide(frames);
        self.trim.target = db_to_gain(self.trim_db.value);
        self.level.target = self.fader.value * crossfade;
    }

    /// What the room hears of a frame, and what the headphones do.
    #[inline]
    pub fn run(&mut self, frame: Frame, gate: f32, per_frame: f32) -> (Frame, Frame) {
        let trim = self.trim.step(per_frame);
        let level = self.level.step(per_frame);
        let monitor = self.monitor.step(per_frame);
        let channel = self.eq.run(frame.map(|sample| sample * trim));
        let channel = self.filter.run(channel);
        let heard = channel.map(|sample| sample * level);
        let heard = self.echo.run(heard, per_frame).map(|sample| sample * gate);
        (heard, channel.map(|sample| sample * monitor))
    }

    /// Shows the loudest of the last so many frames, or else falls from what was louder.
    pub fn meter(&mut self, peak: f32, frames: usize) {
        let release = libm::expf(-(frames as f32) / (0.3 * self.sample_rate as f32));
        self.peak = peak.max(self.peak * release);
    }
}
