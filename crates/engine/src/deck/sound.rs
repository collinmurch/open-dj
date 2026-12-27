//! What a deck plays, chunk by chunk, without a click however it is moved.

use super::Deck;
use crate::{Frame, Track, dsp::Smooth};
use alloc::sync::Arc;

const DECLICK_SECONDS: f64 = 0.004;
/// How long it takes to come back into step with the playhead, which has to be over by the beat.
const SPLICE_SECONDS: f64 = 0.01;
/// The furthest the sound is from the playhead before it comes back without waiting for a beat.
const MOST_DRIFT_SECONDS: f64 = 0.015;

/// What a deck was playing before a discontinuity, fading out under what replaced it.
#[derive(Clone, Debug)]
pub(super) struct Ghost {
    track: Arc<Track>,
    position: f64,
    step: f64,
    gain: f32,
    /// How long it takes to fade out.
    seconds: f64,
}

impl Deck {
    /// Leaves the sound with the playhead.
    pub(super) fn leave_ghost(&mut self) {
        self.ghost = match &self.track {
            Some(track) if self.is_sounding() => Some(Ghost {
                track: track.clone(),
                position: self.position + self.drift,
                step: self.step,
                gain: self.fade as f32 * self.motion.current(),
                seconds: DECLICK_SECONDS,
            }),
            _ => None,
        };
        self.fade = 0.0;
        self.drift = 0.0;
    }

    /// Brings the sound back to the playhead just before a beat, so that beats are heard whole and
    /// on time.
    fn keep_in_step(&mut self, chunk: f64, step: f64) {
        /// Too little to hear.
        const IN_STEP_SECONDS: f64 = 0.001;
        let Some(track) = self.track.clone() else {
            return;
        };
        let drift = self.drift.abs() / track.sample_rate;
        if drift < IN_STEP_SECONDS || self.fade < 1.0 {
            return;
        }
        let beat_is_near = track.grid.as_ref().is_some_and(|grid| {
            let next = grid.frame_at(libm::ceil(grid.beat_at(self.position)));
            // Whichever of the two gets there first.
            let ahead = self.position + self.drift.max(0.0);
            let seconds = (next - ahead) / (step * self.output_rate);
            seconds < SPLICE_SECONDS + 2.0 * chunk
        });
        if beat_is_near || drift > MOST_DRIFT_SECONDS {
            let heard = self.position + self.drift;
            let length = SPLICE_SECONDS * track.sample_rate;
            let drift = track.most_alike(heard, self.position, length) - self.position;
            self.leave_ghost();
            self.drift = drift;
            if let Some(ghost) = &mut self.ghost {
                ghost.seconds = SPLICE_SECONDS;
            }
        }
    }

    /// Mixes one chunk into the buses while the playhead moves to `end`. `beat` is how many seconds
    /// one lasts.
    pub fn render(
        &mut self,
        end: f64,
        crossfade: f32,
        beat: f64,
        main: &mut [Frame],
        cue: &mut [Frame],
    ) {
        let frames = main.len();
        let per_frame = Smooth::coefficient(self.output_rate, 1);
        let seconds = frames as f64 / self.output_rate;
        self.move_controls(frames as f64, beat);
        self.channel.glide(frames, crossfade);

        let mut step = (end - self.position) / frames as f64;
        let in_key = self.playing && !self.is_held() && step > 0.0;
        if in_key {
            self.keep_in_step(seconds, step);
        }
        let start = self.position + self.drift;
        if in_key {
            let sound = self.source_frames(1.0) * libm::exp2(self.key / 12.0);
            let behind = (sound - step) * frames as f64;
            step = sound;
            self.drift += behind;
        }
        self.step = step;
        if self.is_held() {
            let speed = step.abs() / self.source_frames(1.0);
            self.motion.target = (4.0 * speed).min(1.0) as f32;
        }
        let sounding = self.is_sounding();
        if sounding {
            self.gate.target = 1.0;
        }
        let ghost = self.ghost.as_ref();
        let fade_seconds = ghost.map_or(DECLICK_SECONDS, |ghost| ghost.seconds);
        let fade_step = 1.0 / (fade_seconds * self.output_rate);
        let mut peak = 0.0f32;
        // An echo that cannot be heard waits, to go on with the rest.
        let is_shut = self.gate.target == 0.0 && self.gate.is_settled() && self.ghost.is_none();
        let audible = if is_shut { 0 } else { frames };

        for (index, (main, cue)) in main.iter_mut().zip(cue).take(audible).enumerate() {
            let mut frame = Frame::default();
            let motion = self.motion.step(per_frame);
            if sounding && let Some(track) = &self.track {
                let gain = self.fade as f32 * motion;
                frame = track
                    .sample(start + step * index as f64)
                    .map(|sample| sample * gain);
            }
            if let Some(ghost) = &mut self.ghost {
                let gain = ghost.gain * (1.0 - self.fade as f32);
                let old = ghost.track.sample(ghost.position);
                frame = core::array::from_fn(|ch| frame[ch] + old[ch] * gain);
                ghost.position += ghost.step;
            }
            self.fade = (self.fade + fade_step).min(1.0);

            let gate = self.gate.step(per_frame);
            let (heard, monitored) = self.channel.run(frame, gate, per_frame);
            for ch in 0..2 {
                main[ch] += heard[ch];
                cue[ch] += monitored[ch];
                peak = peak.max(heard[ch].abs());
            }
        }

        if self.fade >= 1.0 {
            self.ghost = None;
        }
        self.channel.meter(peak, frames);
        self.arrive(end);
    }
}
