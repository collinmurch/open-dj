use analysis::decode;
use std::{env, fs, path::PathBuf, process};

const RATE: u32 = 8_000;
/// Long enough to be decoded in parts.
const FRAMES: usize = 5 << 19;

/// A mono file that claims to have `claimed` frames.
fn wav(name: &str, samples: &[i16], claimed: usize) -> PathBuf {
    let size = claimed as u32 * 2;
    let mut bytes = Vec::new();
    for part in [&b"RIFF"[..], &(size + 36).to_le_bytes(), b"WAVEfmt "] {
        bytes.extend(part);
    }
    for word in [16, 1 << 16 | 1, RATE, RATE * 2, 16 << 16 | 2] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    let path = env::temp_dir().join(format!("{name}-{}.wav", process::id()));
    fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn parts_of_a_long_file_meet_exactly() {
    // No two nearby samples are alike.
    let samples = (0..FRAMES).map(|index| (index * 7_919) as i16);
    let samples = samples.collect::<Vec<_>>();
    let path = wav("whole", &samples, FRAMES);
    let audio = decode(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(audio.sample_rate, f64::from(RATE));
    assert_eq!(audio.frames.len(), FRAMES);
    let expected = samples.iter().map(|sample| f32::from(*sample) / 32_768.0);
    let mut both = audio.frames.iter().zip(expected);
    assert!(both.all(|(frame, sample)| *frame == [sample; 2]));
}

#[test]
fn what_is_missing_from_a_long_file_is_not_silence() {
    let path = wav("cut", &vec![1_000; FRAMES], FRAMES * 2);
    let audio = decode(&path);
    fs::remove_file(path).unwrap();
    assert!(audio.is_err());
}
