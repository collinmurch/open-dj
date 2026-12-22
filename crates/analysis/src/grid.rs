use crate::Audio;
use engine::BeatGrid;

/// Onset-strength samples per second.
const RATE: f64 = 400.0;
const SLOWEST_BPM: f64 = 60.0;
const FASTEST_BPM: f64 = 200.0;
const USUAL_BPM: f64 = 125.0;

/// Fits one steady tempo to the whole track. `None` when nothing repeats.
pub fn find_beats(audio: &Audio) -> Option<BeatGrid> {
    let onsets = onsets(audio);
    let coarse = coarse_period(&onsets)?;
    let (first, period) = fit(&onsets, coarse, strongest_phase(&onsets, coarse));

    let frames_per_onset = audio.sample_rate / RATE;
    let first = first - (first / period).floor() * period;
    let beats = (0..)
        .map(|beat| (first + f64::from(beat) * period) * frames_per_onset)
        .take_while(|&frame| frame < audio.frames.len() as f64)
        .collect::<Vec<_>>();
    BeatGrid::new(beats)
}

/// How sharply loudness rises at each moment.
fn onsets(audio: &Audio) -> Vec<f32> {
    let hop = audio.sample_rate / RATE;
    let loudness = (0..(audio.frames.len() as f64 / hop) as usize)
        .map(|index| {
            let start = (index as f64 * hop) as usize;
            let end = ((index + 1) as f64 * hop) as usize;
            let window = &audio.frames[start..end.min(audio.frames.len())];
            let energy = window
                .iter()
                .map(|frame| (frame[0] + frame[1]).powi(2))
                .sum::<f32>();
            (1.0 + 100.0 * energy / window.len() as f32).ln()
        })
        .collect::<Vec<_>>();
    // Comparing against the recent maximum ignores ripple within a bass cycle.
    (0..loudness.len())
        .map(|index| {
            let recent = loudness[index.saturating_sub(8)..index]
                .iter()
                .fold(0.0f32, |a, &b| a.max(b));
            (loudness[index] - recent).max(0.0)
        })
        .collect()
}

fn coarse_period(onsets: &[f32]) -> Option<f64> {
    let similarity = |lag: usize| {
        onsets
            .iter()
            .zip(onsets.get(lag..).unwrap_or_default())
            .map(|(a, b)| f64::from(a * b))
            .sum::<f64>()
    };
    let shortest = (60.0 / FASTEST_BPM * RATE) as usize;
    let longest = (60.0 / SLOWEST_BPM * RATE) as usize;
    let by_lag = (0..=longest * 4 + 4).map(similarity).collect::<Vec<_>>();
    let near = |lag: usize| by_lag[lag - 2..=lag + 2].iter().sum::<f64>();
    let score = |lag: usize| {
        let octaves = (60.0 * RATE / lag as f64 / USUAL_BPM).log2();
        let repeats = (1..=4).map(|bar| near(lag * bar)).sum::<f64>() / 4.0;
        repeats * (-0.5 * octaves * octaves).exp()
    };
    let best = (shortest..=longest).max_by(|&a, &b| score(a).total_cmp(&score(b)))?;
    (near(best) > 0.1 * by_lag[0]).then_some(best as f64)
}

fn strongest_phase(onsets: &[f32], period: f64) -> f64 {
    let window = &onsets[..onsets.len().min((period * 32.0) as usize)];
    let strength = |phase: usize| {
        (0..32)
            .filter_map(|beat| window.get((phase as f64 + f64::from(beat) * period) as usize))
            .sum::<f32>()
    };
    (0..period as usize)
        .max_by(|&a, &b| strength(a).total_cmp(&strength(b)))
        .unwrap_or(0) as f64
}

/// Least-squares line through the onset nearest each predicted beat, over ever longer spans, so
/// the tempo is known well enough at each length to predict the next.
fn fit(onsets: &[f32], mut period: f64, mut first: f64) -> (f64, f64) {
    let total = onsets.len() as f64;
    let mut beats = 16.0;
    loop {
        let reach = (period * 0.12) as i64;
        let points = (0..)
            .map(|beat| (f64::from(beat), first + f64::from(beat) * period))
            .take_while(|&(beat, time)| beat < beats && time < total)
            .filter_map(|(beat, time)| {
                let around = (time.round() as i64 - reach).max(0) as usize;
                let window = onsets.get(around..around + 2 * reach as usize)?;
                let (offset, &strength) = window
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.total_cmp(b))?;
                (strength > 0.0).then_some((beat, (around + offset) as f64, f64::from(strength)))
            })
            .collect::<Vec<_>>();
        let weight = points.iter().map(|point| point.2).sum::<f64>();
        let mean = |value: fn(&(f64, f64, f64)) -> f64| {
            points
                .iter()
                .map(|point| value(point) * point.2)
                .sum::<f64>()
                / weight
        };
        let (mean_beat, mean_time) = (mean(|point| point.0), mean(|point| point.1));
        let spread = points
            .iter()
            .map(|(beat, _, weight)| weight * (beat - mean_beat).powi(2))
            .sum::<f64>();
        if spread > 0.0 {
            let slope = points
                .iter()
                .map(|(beat, time, weight)| weight * (beat - mean_beat) * (time - mean_time))
                .sum::<f64>();
            period = slope / spread;
            first = mean_time - mean_beat * period;
        }
        if beats * period >= total {
            return (first, period);
        }
        beats *= 2.0;
    }
}
