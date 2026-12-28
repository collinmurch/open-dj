use analysis::{Audio, find_beats};
use std::f64::consts::TAU;

const RATE: f64 = 44_100.0;

/// Four-on-the-floor with off-beat hats, a bass drone and noise, starting after `first` seconds.
fn house(bpm: f64, first: f64, seconds: f64, pickup: Option<f64>) -> Audio {
    let mut noise = 1u32;
    let mut noise = move || {
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        f64::from(noise) / f64::from(u32::MAX) * 2.0 - 1.0
    };
    let beat = 60.0 / bpm;
    let frames = (0..(seconds * RATE) as usize)
        .map(|index| {
            let time = index as f64 / RATE;
            let since = |start: f64| (time >= start).then(|| (time - start) % beat);
            let kick = since(first).map_or(0.0, |t| {
                (-t * 22.0).exp() * (314.0 * t + 6.0 * (1.0 - (-t * 40.0).exp())).sin()
            });
            let hat = since(first + beat / 2.0).map_or(0.0, |t| (-t * 90.0).exp() * noise());
            let hit = pickup.filter(|&start| time >= start);
            let hit = hit.map_or(0.0, |start| (-(time - start) * 50.0).exp() * noise());
            let drone = (691.0 * time).sin();
            let sample = 0.8 * kick + 0.2 * hat + 0.6 * hit + 0.05 * drone + 0.003 * noise();
            [sample as f32; 2]
        })
        .collect();
    Audio {
        sample_rate: RATE,
        frames,
    }
}

/// The largest error of any detected beat, in milliseconds.
fn worst_error(audio: &Audio, bpm: f64, first: f64) -> f64 {
    let grid = find_beats(audio).expect("a grid");
    let found = grid.bpm(RATE);
    assert!((found - bpm).abs() < 0.01, "heard {found}, not {bpm}");
    grid.beats()
        .iter()
        .map(|beat| {
            let beats = (beat / RATE - first) * bpm / 60.0;
            (beats - beats.round()).abs() * 60_000.0 / bpm
        })
        .fold(0.0, f64::max)
}

#[test]
fn every_beat_of_a_six_minute_track_is_within_five_milliseconds() {
    std::thread::scope(|scope| {
        for bpm in [90.0, 120.0, 123.45, 126.0, 128.0, 140.0, 174.0] {
            scope.spawn(move || {
                let error = worst_error(&house(bpm, 0.5, 360.0, None), bpm, 0.5);
                assert!(error < 5.0, "{bpm} BPM was {error:.1} ms out");
            });
        }
    });
}

#[test]
fn a_pickup_hit_does_not_move_the_grid() {
    let error = worst_error(&house(128.0, 0.5, 60.0, Some(0.2)), 128.0, 0.5);
    assert!(error < 5.0, "{error:.1} ms out");
}

#[test]
fn an_intro_without_kicks_does_not_move_the_grid() {
    // The first minute and a later break have only a bass note, between the beats.
    let (bpm, beat) = (126.0, 60.0 / 126.0);
    let mut audio = house(bpm, 0.5, 300.0, None);
    for (index, frame) in audio.frames.iter_mut().enumerate() {
        let time = index as f64 / RATE;
        let since = (time - 0.5 - beat / 4.0).rem_euclid(beat);
        let bass = 0.3 * (-since * 8.0).exp() * (345.0 * since).sin();
        let resting = time < 60.0 || (150.0..180.0).contains(&time);
        let rest = if resting { 0.0 } else { frame[0] };
        *frame = [rest + bass as f32; 2];
    }
    let error = worst_error(&audio, bpm, 0.5);
    assert!(error < 5.0, "{error:.1} ms out");
}

#[test]
fn a_loud_off_beat_is_not_the_beat() {
    // The song is louder than the kicks between them, but not as deep.
    let (bpm, beat) = (124.0, 60.0 / 124.0);
    let mut audio = house(bpm, 0.5, 120.0, None);
    for (index, frame) in audio.frames.iter_mut().enumerate() {
        let since = (index as f64 / RATE - 0.5 - beat / 2.0).rem_euclid(beat);
        let stab = 1.2 * (-since * 15.0).exp() * (TAU * 330.0 * since).sin();
        *frame = [frame[0] + stab as f32; 2];
    }
    let error = worst_error(&audio, bpm, 0.5);
    assert!(error < 5.0, "{error:.1} ms out");
}

#[test]
fn a_loud_sixteenth_is_not_the_beat() {
    let (bpm, beat) = (125.0, 60.0 / 125.0);
    let mut audio = house(bpm, 0.5, 120.0, None);
    for (index, frame) in audio.frames.iter_mut().enumerate() {
        let since = (index as f64 / RATE - 0.5 - beat * 0.75).rem_euclid(beat);
        let stab = 0.8 * (-since * 15.0).exp() * (TAU * 330.0 * since).sin();
        *frame = [frame[0] + stab as f32; 2];
    }
    let error = worst_error(&audio, bpm, 0.5);
    assert!(error < 5.0, "{error:.1} ms out");
}

#[test]
fn a_shuffled_passage_does_not_change_the_tempo() {
    // Its hits come later in each beat, bar by bar, as though it were slower.
    let (bpm, beat) = (130.0, 60.0 / 130.0);
    let mut audio = house(bpm, 0.5, 240.0, None);
    for (index, frame) in audio.frames.iter_mut().enumerate() {
        let time = index as f64 / RATE - 90.0;
        if (0.0..40.0).contains(&time) {
            let since = time.rem_euclid(beat * 1.003);
            let stab = 1.5 * (-since * 15.0).exp() * (TAU * 330.0 * since).sin();
            *frame = [stab as f32; 2];
        }
    }
    let error = worst_error(&audio, bpm, 0.5);
    assert!(error < 5.0, "{error:.1} ms out");
}

#[test]
fn a_drone_has_no_beats() {
    let frames = (0..441_000).map(|index| [(f64::from(index) * 0.01).sin() as f32; 2]);
    let audio = Audio {
        sample_rate: RATE,
        frames: frames.collect(),
    };
    assert_eq!(find_beats(&audio), None);
}
