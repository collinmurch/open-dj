use crate::Audio;
use engine::Band;
use std::f32::consts::TAU;

/// Peak level of each band over time, scaled so the loudest peak is 255.
#[derive(Debug)]
pub struct Waveform {
    bins: Vec<[u8; 3]>,
}

impl Waveform {
    pub const BINS_PER_SECOND: f64 = 200.0;

    pub fn new(audio: &Audio) -> Self {
        let pole = |hz: f32| 1.0 - (-TAU * hz / audio.sample_rate as f32).exp();
        let (bass, treble) = (pole(160.0), pole(2_500.0));
        let (mut below_bass, mut below_treble) = (0.0f32, 0.0f32);
        let mut peaks: Vec<[f32; 3]> = Vec::new();
        for (index, frame) in audio.frames.iter().enumerate() {
            let bin = (index as f64 / audio.sample_rate * Self::BINS_PER_SECOND) as usize;
            if bin == peaks.len() {
                peaks.push([0.0; 3]);
            }
            let sample = (frame[0] + frame[1]) / 2.0;
            below_bass += (sample - below_bass) * bass;
            below_treble += (sample - below_treble) * treble;
            let bands = [below_bass, below_treble - below_bass, sample - below_treble];
            for (peak, band) in peaks[bin].iter_mut().zip(bands) {
                *peak = peak.max(band.abs());
            }
        }
        let loudest = peaks.iter().flatten().fold(f32::EPSILON, |a, &b| a.max(b));
        let bins = peaks
            .into_iter()
            .map(|bin| bin.map(|peak| (peak / loudest * 255.0).round() as u8))
            .collect();
        Self { bins }
    }

    /// The loudest level of `band` between two times, from 0 to 1. Silent outside the track.
    pub fn level(&self, band: Band, from: f64, to: f64) -> f32 {
        let index = |seconds: f64| (seconds * Self::BINS_PER_SECOND).floor() as i64;
        let last = index(to).min(self.bins.len() as i64 - 1);
        (index(from).max(0)..=last)
            .map(|bin| self.bins[bin as usize][band as usize])
            .max()
            .map_or(0.0, |peak| f32::from(peak) / 255.0)
    }
}
