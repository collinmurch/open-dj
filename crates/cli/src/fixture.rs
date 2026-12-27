use anyhow::{Context as _, bail, ensure};
use std::{
    f64::consts::TAU,
    fs,
    path::{Path, PathBuf},
};

const RATE: u32 = 44_100;

/// `Low Tide, 120 bpm, 60 seconds` is a synthetic track whose tempo is known exactly. Only a title is a
/// damaged file.
#[derive(Debug)]
pub struct Fixture<'a> {
    name: &'a str,
    bpm: Option<f64>,
    seconds: f64,
}

impl<'a> Fixture<'a> {
    pub fn parse(text: &'a str) -> anyhow::Result<Self> {
        const EXAMPLE: &str = "a made up song is such as: Low Tide, 120 bpm, 60 seconds";
        let parts = text.split(", ").collect::<Vec<_>>();
        let number = |part: &str, unit| part.strip_suffix(unit)?.trim_end().parse::<f64>().ok();
        let (name, bpm, seconds) = match parts.as_slice() {
            [name] => (*name, None, 0.0),
            [name, bpm, seconds] => (
                *name,
                Some(number(bpm, " bpm").context(EXAMPLE)?),
                number(seconds, " seconds").context(EXAMPLE)?,
            ),
            _ => bail!(EXAMPLE),
        };
        ensure!(!name.is_empty(), EXAMPLE);
        let is_real = bpm.is_none_or(|bpm| (20.0..=300.0).contains(&bpm));
        ensure!(is_real && (0.0..=3_600.0).contains(&seconds), EXAMPLE);
        Ok(Self { name, bpm, seconds })
    }

    /// Kicks on the beat, hats off it and panned, and a bass note chosen by the name. Tracks of
    /// two minutes or more have an intro, a break and an outro without kicks.
    pub fn write(&self, folder: &Path) -> anyhow::Result<PathBuf> {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let path = folder.join(format!("{}.wav", self.name));
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let Some(bpm) = self.bpm else {
            fs::write(&path, "not audio")?;
            return Ok(path);
        };
        let mut writer = hound::WavWriter::create(&path, spec)?;
        let beat = 60.0 / bpm;
        let first = 0.25;
        // A space counts as `_`, as when the approved screenshots were made.
        let letters = self.name.replace(' ', "_");
        let letters = letters.bytes().map(u32::from).sum::<u32>();
        let note = 55.0 * f64::from(letters % 12 / 2 + 6) / 6.0;
        let arranged = self.seconds >= 120.0;
        let mut noise = 1u32;
        for index in 0..(self.seconds * f64::from(RATE)) as usize {
            let time = index as f64 / f64::from(RATE);
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let hiss = f64::from(noise) / f64::from(u32::MAX) * 2.0 - 1.0;
            let since = |start: f64| {
                let beats = (time - start) / beat;
                (beats >= 0.0).then(|| (beats - beats.floor()) * beat)
            };
            let kick = since(first).map_or(0.0, |t| {
                fade(t * 18.0) * (TAU * (48.0 * t + 1.2 * (1.0 - fade(t * 40.0)))).sin()
            });
            let sixteenth = (time / self.seconds * 16.0) as u32;
            let resting = arranged && matches!(sixteenth, 0 | 8 | 9 | 15);
            let kick = if resting { 0.0 } else { kick };
            let hat = since(first + beat / 2.0).map_or(0.0, |t| fade(t * 60.0) * hiss);
            let bass = since(first + beat / 4.0).map_or(0.0, |t| {
                fade(t * 5.0) * (1.0 - fade(t * 200.0)) * (TAU * note * time).sin()
            });
            for pan in [0.8, 1.2] {
                let sample = 0.6 * kick + 0.16 * hat * pan + 0.16 * bass;
                writer.write_sample((sample.clamp(-1.0, 1.0) * f64::from(i16::MAX)) as i16)?;
            }
        }
        writer.finalize()?;
        Ok(path)
    }
}

/// Falls from 1 towards silence. Once inaudible it is exactly zero, which is far quicker to find.
fn fade(age: f64) -> f64 {
    if age < 16.0 { (-age).exp() } else { 0.0 }
}
