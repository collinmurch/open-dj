use engine::Track;
use std::f32::consts::TAU;

/// Peak level of each `Band` over time, scaled so the loudest peak is 255.
#[derive(Debug)]
pub struct Waveform {
    /// The peaks, then repeatedly at half the detail, down to one bin.
    levels: Vec<Vec<[u8; 3]>>,
}

impl Waveform {
    pub const BINS_PER_SECOND: f64 = 200.0;

    pub fn new(track: &Track) -> Self {
        let pole = |hz: f32| 1.0 - (-TAU * hz / track.sample_rate as f32).exp();
        let (bass, treble) = (pole(160.0), pole(2_500.0));
        let (mut below_bass, mut below_treble) = (0.0f32, 0.0f32);
        let mut peaks: Vec<[f32; 3]> = Vec::new();
        for (index, frame) in track.frames().iter().enumerate() {
            let bin = (index as f64 / track.sample_rate * Self::BINS_PER_SECOND) as usize;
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
            .collect::<Vec<[u8; 3]>>();
        let mut levels = vec![bins];
        while let Some(finer) = levels.last().filter(|bins| bins.len() > 1) {
            let louder = |a: [u8; 3], b: &[u8; 3]| [0, 1, 2].map(|band| a[band].max(b[band]));
            let coarser = finer
                .chunks(2)
                .map(|pair| pair.iter().fold([0; 3], louder))
                .collect();
            levels.push(coarser);
        }
        Self { levels }
    }

    pub fn bytes(&self) -> usize {
        self.levels
            .iter()
            .map(|level| level.capacity() * size_of::<[u8; 3]>())
            .sum()
    }

    /// The loudest level of each band between two times, from 0 to 1. Silent outside the track.
    /// Long spans use coarser levels, which is fast but may include a little of what surrounds
    /// them.
    pub fn peaks(&self, from: f64, to: f64) -> [f32; 3] {
        let span = (to - from) * Self::BINS_PER_SECOND;
        // At least four bins per span, so that its ends are accurate to a quarter.
        let detail = ((span / 4.0).max(1.0).log2() as usize).min(self.levels.len() - 1);
        let bins = &self.levels[detail];
        let scale = Self::BINS_PER_SECOND / f64::from(1u32 << detail);
        let index = |seconds: f64| (seconds * scale).floor() as i64;
        let last = index(to).min(bins.len() as i64 - 1);
        let mut peaks = [0; 3];
        for bin in index(from).max(0)..=last {
            for (peak, level) in peaks.iter_mut().zip(bins[bin as usize]) {
                *peak = level.max(*peak);
            }
        }
        peaks.map(|peak| f32::from(peak) / 255.0)
    }
}
