use analysis::{Audio, decode};
use std::{f64::consts::TAU, fmt, path::Path};

const WINDOW_SECONDS: f64 = 4.0;
const BANDS: [&str; 3] = ["low", "mid", "high"];

/// How a mix differs from a recording of someone else doing it. Songs may not be the same version,
/// and are never the same loudness, so this compares when each part of the sound comes and goes.
#[derive(Debug)]
pub struct Comparison(Vec<Window>);

#[derive(Debug)]
struct Window {
    ours: [f64; 3],
    theirs: [f64; 3],
    /// How many milliseconds later we are, where the music is alike enough to tell.
    late: Option<f64>,
}

impl Window {
    fn difference(&self, band: usize) -> f64 {
        self.ours[band] - self.theirs[band]
    }
}

/// `start` is where in their recording ours begins, in seconds.
pub fn compare(ours: &Path, theirs: &Path, start: f64) -> anyhow::Result<Comparison> {
    let (ours, theirs) = (decode(ours)?, decode(theirs)?);
    let length = |audio: &Audio| audio.frames.len() as f64 / audio.sample_rate;
    let seconds = length(&ours).min(length(&theirs) - start).max(0.0);
    let ours = Levels::new(&ours, 0.0, seconds);
    let theirs = Levels::new(&theirs, start, seconds);
    let mut windows = ours
        .windows()
        .into_iter()
        .zip(theirs.windows())
        .zip(ours.lateness(&theirs).into_iter().chain([None]))
        .map(|((ours, theirs), late)| Window { ours, theirs, late })
        .collect::<Vec<_>>();
    // Recordings differ in loudness, so only changes of it can be compared.
    for band in 0..BANDS.len() {
        let usual = median(windows.iter().map(|window| window.difference(band)));
        for window in &mut windows {
            window.ours[band] -= usual.unwrap_or_default();
        }
    }
    Ok(Comparison(windows))
}

fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut values = values.collect::<Vec<_>>();
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// The energy in each band, every millisecond.
struct Levels(Vec<[f64; 3]>);

impl Levels {
    fn new(audio: &Audio, start: f64, seconds: f64) -> Self {
        let rate = audio.sample_rate;
        let count = (seconds * rate) as usize;
        let frames = audio.frames.iter().skip((start * rate) as usize);
        let smoothing = |frequency: f64| 1.0 - (-TAU * frequency / rate).exp();
        let (bass_below, treble_above) = (smoothing(150.0), smoothing(4_000.0));
        let follow = |stages: &mut [f64; 2], sample: f64, smoothing: f64| {
            stages.iter_mut().fold(sample, |sample, stage| {
                *stage += (sample - *stage) * smoothing;
                *stage
            })
        };
        let (mut low, mut dark) = ([0.0; 2], [0.0; 2]);
        let mut levels = vec![[0.0; 3]; (seconds * 1_000.0) as usize + 1];
        for (index, frame) in frames.take(count).enumerate() {
            let sample = f64::from(frame[0] + frame[1]) / 2.0;
            let bass = follow(&mut low, sample, bass_below);
            let not_treble = follow(&mut dark, sample, treble_above);
            let parts = [bass, not_treble - bass, sample - not_treble];
            let level = &mut levels[(index as f64 / rate * 1_000.0) as usize];
            for (sum, part) in level.iter_mut().zip(parts) {
                *sum += part * part;
            }
        }
        Self(levels)
    }

    /// In dB, against how loud each band usually is.
    fn windows(&self) -> Vec<[f64; 3]> {
        let mut windows = self
            .0
            .as_chunks::<{ (WINDOW_SECONDS * 1_000.0) as usize }>()
            .0
            .iter()
            .map(|chunk| {
                std::array::from_fn(|band| {
                    let energy = chunk.iter().map(|level| level[band]).sum::<f64>();
                    10.0 * (energy + 1e-3).log10()
                })
            })
            .collect::<Vec<[f64; 3]>>();
        for band in 0..BANDS.len() {
            let usual = median(windows.iter().map(|window| window[band]));
            for window in &mut windows {
                window[band] -= usual.unwrap_or_default();
            }
        }
        windows
    }

    /// By matching where the sound gets louder, in each window.
    fn lateness(&self, theirs: &Self) -> Vec<Option<f64>> {
        /// In milliseconds.
        const STEP: usize = 5;
        const REACH: i64 = 250 / STEP as i64;
        /// Different songs at the same tempo are far less alike than this, and the same one, more.
        const ALIKE: f64 = 0.6;

        let (ours, theirs) = (rises(&self.0, STEP), rises(&theirs.0, STEP));
        let size = (WINDOW_SECONDS * 1_000.0) as usize / STEP;
        let late = |(index, theirs): (usize, &[f64])| {
            let likeness = |lag: i64| {
                let start = usize::try_from((index * size) as i64 + lag).ok()?;
                alike(ours.get(start..start + theirs.len())?, theirs)
            };
            (-REACH..=REACH)
                .filter_map(|lag| Some((lag, likeness(lag)?)))
                .max_by(|(_, a), (_, b)| a.total_cmp(b))
                .filter(|(_, likeness)| *likeness > ALIKE)
                .map(|(lag, _)| (lag * STEP as i64) as f64)
        };
        theirs.chunks_exact(size).enumerate().map(late).collect()
    }
}

/// How sharply the sound gets louder, in all bands together, every `step` milliseconds.
fn rises(levels: &[[f64; 3]], step: usize) -> Vec<f64> {
    /// Over this much sound, a beat stands out from the waves it is made of.
    const LISTEN: usize = 25;
    let loudness = levels
        .windows(LISTEN)
        .step_by(step)
        .map(|chunk| {
            std::array::from_fn(|band| {
                let energy = chunk.iter().map(|level| level[band]).sum::<f64>();
                (energy + 1e-3).ln()
            })
        })
        .collect::<Vec<[f64; 3]>>();
    let rise = |pair: &[[f64; 3]]| {
        let bands = pair[1].iter().zip(pair[0]);
        bands.map(|(after, before)| (after - before).max(0.0)).sum()
    };
    loudness.windows(2).map(rise).collect()
}

/// 1 for the same shape, and 0 for nothing in common.
fn alike(a: &[f64], b: &[f64]) -> Option<f64> {
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len().max(1) as f64;
    let (mean_a, mean_b) = (mean(a), mean(b));
    let (mut both, mut only_a, mut only_b) = (0.0, 0.0, 0.0);
    for (a, b) in a.iter().zip(b) {
        let (a, b) = (a - mean_a, b - mean_b);
        both += a * b;
        only_a += a * a;
        only_b += b * b;
    }
    (only_a > 0.0 && only_b > 0.0).then(|| both / (only_a * only_b).sqrt())
}

impl fmt::Display for Comparison {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(windows) = self;
        writeln!(
            formatter,
            "Loudness in dB, ours then theirs, with a * for each 3 dB apart. Late is how many ms \
             our\nbeats come after theirs, shown where the music is the same.\n"
        )?;
        write!(formatter, "{:>6}", "time")?;
        for name in BANDS {
            write!(formatter, "   {name:<22}")?;
        }
        writeln!(formatter, "   late")?;
        for (index, window) in windows.iter().enumerate() {
            let time = index as f64 * WINDOW_SECONDS;
            write!(formatter, "{:3}:{:02}", time as u64 / 60, time as u64 % 60)?;
            for band in 0..BANDS.len() {
                let apart = (window.difference(band).abs() / 3.0) as usize;
                let (ours, theirs) = (window.ours[band], window.theirs[band]);
                let stars = "*".repeat(apart.min(10));
                write!(formatter, "   {ours:5.0} {theirs:5.0} {stars:<10}")?;
            }
            match window.late {
                Some(late) => writeln!(formatter, "   {late:4.0}")?,
                None => writeln!(formatter)?,
            }
        }
        write!(formatter, "apart")?;
        for (band, name) in BANDS.iter().enumerate() {
            let apart = windows.iter().map(|window| window.difference(band).abs());
            let mean = apart.sum::<f64>() / windows.len().max(1) as f64;
            write!(formatter, "  {name} {mean:.1} dB")?;
        }
        match median(windows.iter().filter_map(|window| window.late)) {
            Some(late) => writeln!(formatter, "  late {late:.0} ms"),
            None => writeln!(formatter, "  nowhere the same music"),
        }
    }
}
