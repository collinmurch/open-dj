use crate::{
    Frame,
    dsp::{Dial, Smooth},
    range,
};

/// What the headphones play. Set by the listener, never by a mix.
#[derive(Clone, Debug)]
pub struct Headphones {
    pub mix: Dial,
    pub volume: Dial,
    /// Smoothed `mix`, and gain from `volume`.
    room: Smooth,
    gain: Smooth,
}

impl Headphones {
    pub fn new() -> Self {
        Self {
            mix: Dial::new(0.0, range::HEADPHONE_MIX),
            volume: Dial::new(1.0, range::HEADPHONE_VOLUME),
            room: Smooth::new(0.0),
            gain: Smooth::new(1.0),
        }
    }

    pub fn is_easing(&self) -> bool {
        self.mix.is_easing() || self.volume.is_easing()
    }

    /// Turns the monitored decks, in `cue`, into the headphone output.
    pub fn run(&mut self, main: &[Frame], cue: &mut [Frame], sample_rate: f64) {
        let seconds = cue.len() as f64 / sample_rate;
        self.mix.advance(seconds);
        self.volume.advance(seconds);
        // Linear, since both sides contain the same music: equal power would be louder in the
        // middle.
        self.room.target = self.mix.value;
        // Halfway sounds about half as loud.
        self.gain.target = self.volume.value * self.volume.value;
        let per_frame = Smooth::coefficient(sample_rate, 1);
        for (main, cue) in main.iter().zip(cue) {
            let room = self.room.step(per_frame);
            let gain = self.gain.step(per_frame);
            *cue = core::array::from_fn(|ch| (cue[ch] * (1.0 - room) + main[ch] * room) * gain);
        }
    }
}
