use crate::Audio;
use engine::BeatGrid;
use std::{f64::consts::TAU, thread};

/// Onset-strength samples per second.
const RATE: f64 = 400.0;
const SLOWEST_BPM: f64 = 60.0;
const FASTEST_BPM: f64 = 200.0;
const USUAL_BPM: f64 = 125.0;
/// Kick drums are deeper than nearly everything else.
const KICK_HZ: f64 = 100.0;

/// Fits one steady tempo to the whole track. `None` when nothing repeats.
pub fn find_beats(audio: &Audio) -> Option<BeatGrid> {
    let (onsets, kicks, hats) = thread::scope(|scope| {
        let kicks = scope.spawn(|| onsets_of_kicks(audio));
        let hats = scope.spawn(|| onsets_of_hats(audio));
        Some((onsets(audio), kicks.join().ok()?, hats.join().ok()?))
    })?;
    let period = steady_period(&onsets, coarse_period(&onsets)?);
    let clearest = clearest_beat(&onsets, period);

    // The loudest sounds may fall between beats, but kicks fall on them, and hats halfway.
    let (_, first, period) = (0..4)
        .map(|sixteenth| {
            let near = clearest + f64::from(sixteenth) * period / 4.0;
            let (first, period) = fit(&onsets, period, near);
            let halfway = first + period / 2.0;
            let heard = strength(&kicks, period, first) + strength(&hats, period, halfway);
            (heard, first, period)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?;

    let frames_per_onset = audio.sample_rate / RATE;
    let first = first - (first / period).floor() * period;
    let beats = (0..)
        .map(|beat| (first + f64::from(beat) * period) * frames_per_onset)
        .take_while(|&frame| frame < audio.frames.len() as f64)
        .collect::<Vec<_>>();
    BeatGrid::new(beats)
}

fn onsets_of_kicks(audio: &Audio) -> Vec<f32> {
    /// Sounds this deep need only this fraction of the samples.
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

fn onsets_of_hats(audio: &Audio) -> Vec<f32> {
    let mut last = [0.0f32; 3];
    let frames = audio.frames.iter().map(|frame| {
        let sample = (frame[0] + frame[1]) / 2.0;
        // The third difference: only the brightest sounds are left.
        let bright = sample - 3.0 * last[0] + 3.0 * last[1] - last[2];
        last = [sample, last[0], last[1]];
        [bright; 2]
    });
    let frames = frames.collect();
    onsets(&Audio {
        sample_rate: audio.sample_rate,
        frames,
    })
}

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

/// The period near `coarse` that the whole track repeats at. A single passage can mislead by enough
/// to be a beat out by the end.
fn steady_period(onsets: &[f32], coarse: f64) -> f64 {
    /// Beats, half beats and sixteenths. The shorter, the more exact.
    const PARTS: [f64; 3] = [1.0, 2.0, 4.0];
    /// Onsets summed together. No period tried drifts noticeably within them.
    const BLOCK: usize = 512;
    /// How far to look either side, as a part of the period.
    const REACH: f64 = 0.01;

    let blocks = PARTS.map(|part| {
        let turn = TAU * part / coarse;
        let sum = |(index, block): (usize, &[f32])| {
            let start = (index * BLOCK) as f64;
            block
                .iter()
                .zip(0..)
                .fold((0.0, 0.0), |(x, y), (&onset, offset)| {
                    let (sin, cos) = (turn * (start + f64::from(offset))).sin_cos();
                    (x + f64::from(onset) * cos, y + f64::from(onset) * sin)
                })
        };
        onsets
            .chunks(BLOCK)
            .enumerate()
            .map(sum)
            .collect::<Vec<_>>()
    });
    let agreement = |frequency: f64| {
        let parts = PARTS.iter().zip(&blocks).map(|(part, blocks)| {
            let turn = TAU * part * (frequency - 1.0 / coarse) * BLOCK as f64;
            let (x, y) = (0..)
                .zip(blocks)
                .fold((0.0, 0.0), |(x, y), (index, block)| {
                    let (sin, cos) = (turn * (f64::from(index) + 0.5)).sin_cos();
                    (
                        x + block.0 * cos - block.1 * sin,
                        y + block.0 * sin + block.1 * cos,
                    )
                });
            x.hypot(y)
        });
        parts.sum::<f64>()
    };
    // Fine enough to stay within a thirty-second of a beat from end to end.
    let step = 1.0 / (32.0 * onsets.len() as f64);
    let steps = (REACH / coarse / step) as i32;
    (-steps..=steps)
        .map(|index| 1.0 / coarse + f64::from(index) * step)
        .map(|frequency| (agreement(frequency), 1.0 / frequency))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(coarse, |(_, period)| period)
}

/// Dot product, in lanes so that it vectorises. This is most of the work.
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

/// The time of a beat in the middle of the strongest 32. An intro or a break may have no kick, and
/// repeat something else.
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

/// Least-squares line through the onset nearest each predicted beat.
fn fit(onsets: &[f32], period: f64, first: f64) -> (f64, f64) {
    /// Less than half of a sixteenth, so that other sounds are not taken for the beat.
    const REACH: f64 = 0.06;

    let total = onsets.len() as f64;
    let first = first.rem_euclid(period);
    let reach = (period * REACH) as i64;
    let points = (0..)
        .map(|beat| (f64::from(beat), first + f64::from(beat) * period))
        .take_while(|(_, time)| *time < total)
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
        let period = slope / spread;
        (mean_time - mean_beat * period, period)
    } else {
        (first, period)
    }
}
