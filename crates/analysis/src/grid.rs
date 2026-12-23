use crate::Audio;
use engine::BeatGrid;
use std::f64::consts::TAU;

/// Onset-strength samples per second.
const RATE: f64 = 400.0;
const SLOWEST_BPM: f64 = 60.0;
const FASTEST_BPM: f64 = 200.0;
const USUAL_BPM: f64 = 125.0;
/// A kick drum is deeper than nearly everything else.
const KICK_HZ: f64 = 100.0;

/// Fits one steady tempo to the whole track. `None` when nothing repeats.
pub fn find_beats(audio: &Audio) -> Option<BeatGrid> {
    let onsets = onsets(audio);
    let coarse = coarse_period(&onsets)?;
    let (mut first, mut period) = fit(&onsets, coarse, clearest_beat(&onsets, coarse));

    // What is loudest may be between the beats, but the kick is on them.
    let kicks = onsets_of_kicks(audio);
    let off_beat = first + period / 2.0;
    if strength(&kicks, period, off_beat) > strength(&kicks, period, first) {
        (first, period) = fit(&onsets, period, off_beat);
    }

    let frames_per_onset = audio.sample_rate / RATE;
    let first = first - (first / period).floor() * period;
    let beats = (0..)
        .map(|beat| (first + f64::from(beat) * period) * frames_per_onset)
        .take_while(|&frame| frame < audio.frames.len() as f64)
        .collect::<Vec<_>>();
    BeatGrid::new(beats)
}

fn onsets_of_kicks(audio: &Audio) -> Vec<f32> {
    /// So deep a sound is as clear in this fraction of the samples.
    const FEWER: usize = 16;
    let sample_rate = audio.sample_rate / FEWER as f64;
    let follow = (1.0 - (-TAU * KICK_HZ / sample_rate).exp()) as f32;
    let mut stages = [0.0f32; 2];
    let frames = audio.frames.as_chunks::<FEWER>().0.iter().map(|chunk| {
        let mean = chunk.iter().map(|frame| frame[0] + frame[1]).sum::<f32>() / FEWER as f32;
        let deep = stages.iter_mut().fold(mean, |sample, stage| {
            *stage += (sample - *stage) * follow;
            *stage
        });
        [deep / 2.0; 2]
    });
    let frames = frames.collect();
    onsets(&Audio {
        sample_rate,
        frames,
    })
}

/// How strong the onsets are around every beat of the track.
fn strength(onsets: &[f32], period: f64, first: f64) -> f32 {
    let reach = period * 0.12;
    let first = first - (first / period).floor() * period;
    (0..)
        .map(|beat| first + f64::from(beat) * period)
        .take_while(|time| time + reach < onsets.len() as f64)
        .flat_map(|time| &onsets[(time - reach).max(0.0) as usize..(time + reach) as usize])
        .sum()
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
    let similarity = |lag: usize| product(onsets, onsets.get(lag..).unwrap_or_default());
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

/// The sum of `a[i] * b[i]`, in lanes so that it vectorises: this is most of the work.
fn product(a: &[f32], b: &[f32]) -> f64 {
    const LANES: usize = 16;
    let mut sums = [0.0f32; LANES];
    let (a, b) = (a.as_chunks::<LANES>().0, b.as_chunks::<LANES>().0);
    for (a, b) in a.iter().zip(b) {
        for lane in 0..LANES {
            sums[lane] += a[lane] * b[lane];
        }
    }
    sums.into_iter().map(f64::from).sum()
}

/// The time of a beat in the middle of the 32 that stand out most. An intro or a break may have
/// no kick, and something else that repeats.
fn clearest_beat(onsets: &[f32], period: f64) -> f64 {
    let strength = |first: usize| {
        (0..32)
            .filter_map(|beat| onsets.get((first as f64 + f64::from(beat) * period) as usize))
            .sum::<f32>()
    };
    let first = (0..onsets.len())
        .max_by(|&a, &b| strength(a).total_cmp(&strength(b)))
        .unwrap_or(0);
    first as f64 + 16.0 * period
}

/// Least-squares line through the onset nearest each predicted beat, over ever longer spans around
/// the first guess, so the tempo is known well enough at each length to predict the next.
fn fit(onsets: &[f32], mut period: f64, mut first: f64) -> (f64, f64) {
    let total = onsets.len() as f64;
    let mut beats = 16;
    loop {
        let reach = (period * 0.12) as i64;
        let points = (-beats..beats)
            .map(|beat| (f64::from(beat), first + f64::from(beat) * period))
            .filter(|(_, time)| (0.0..total).contains(time))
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
        if f64::from(beats) * period >= total {
            return (first, period);
        }
        beats *= 2;
    }
}
