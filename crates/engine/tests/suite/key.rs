use crate::rig::{Rig, peak, steady, tone, track};
use engine::{DeckCommand::*, DeckId::*, Frame, Pace};
use std::f64::consts::TAU;

const RATE: f64 = 48_000.0;

fn playing(tempo: f64, wave: impl Fn(f64) -> Frame) -> Rig {
    let mut rig = Rig::new(RATE);
    let beats = steady(120.0, 0.0, 20.0);
    rig.send(
        A,
        [
            Load(track(44_100.0, 20.0, beats, wave)),
            Tempo(tempo, Pace::AT_ONCE),
            TogglePlay,
        ],
    );
    rig.run(0.1);
    rig
}

/// How much of `frequency` there is, where a steady wave of height 1 has 1.
fn amount(frames: &[Frame], frequency: f64) -> f64 {
    let (mut sine, mut cosine) = (0.0, 0.0);
    for (index, frame) in frames.iter().enumerate() {
        let (sin, cos) = (TAU * frequency * index as f64 / RATE).sin_cos();
        sine += f64::from(frame[0]) * sin;
        cosine += f64::from(frame[0]) * cos;
    }
    2.0 * f64::hypot(sine, cosine) / frames.len() as f64
}

#[test]
fn tempo_does_not_change_the_key() {
    for tempo in [0.92, 0.98, 1.024, 1.08] {
        for frequency in [55.0, 220.0, 440.0, 1_900.0] {
            let wave = |time: f64| [(0.5 * (TAU * frequency * time).sin()) as f32; 2];
            let mut rig = playing(tempo, wave);
            let (main, _) = rig.run(4.0);
            let quietest = main.chunks(960).map(peak).fold(1.0, f32::min);
            assert!(
                quietest > 0.3,
                "{frequency} Hz at {tempo} dips to {quietest}"
            );
            let (kept, moved) = (amount(&main, frequency), amount(&main, frequency * tempo));
            assert!(
                kept > 2.0 * moved,
                "{frequency} Hz at {tempo}: {kept} against {moved}"
            );
        }
    }
}

#[test]
fn beats_are_heard_on_time_and_whole() {
    let click = |time: f64| {
        let since = time.rem_euclid(0.5);
        let level = if since < 0.004 { 0.8 } else { 0.0 };
        [level * (TAU * 1_000.0 * since).cos() as f32; 2]
    };
    for tempo in [0.95, 1.024, 1.08] {
        let mut rig = playing(tempo, click);
        let before = rig.engine.snapshot().decks[0].position;
        let (main, _) = rig.run(5.0);
        let mut quiet_since = 0.0;
        let mut beats = 0;
        for (index, frame) in main.iter().enumerate() {
            let time = index as f64 / RATE;
            if frame[0].abs() < 0.3 {
                continue;
            }
            if time - quiet_since > 0.1 {
                let beat = (before + time * tempo) / 0.5;
                let late = (beat - beat.round()) * 0.5 / tempo;
                assert!(late.abs() < 0.008, "at {tempo} a beat is {late} s late");
                beats += 1;
            }
            quiet_since = time;
        }
        let expected = 5.0 * tempo / 0.5;
        assert!(
            (f64::from(beats) - expected).abs() <= 1.0,
            "{beats} beats at {tempo}"
        );
    }
}

#[test]
fn normal_speed_is_left_alone() {
    let mut rig = playing(1.0, tone);
    let (main, _) = rig.run(1.0);
    assert!((amount(&main, 220.0) - f64::from(peak(&main))).abs() < 0.01);
}

#[test]
fn a_key_is_chosen_in_semitones_without_changing_the_speed() {
    let wave = |time: f64| [(0.5 * (TAU * 440.0 * time).sin()) as f32; 2];
    for (semitones, frequency) in [(5.0, 587.33), (-12.0, 220.0), (12.0, 880.0)] {
        let mut rig = playing(1.02, wave);
        rig.send(A, [Key(semitones)]);
        rig.run(0.1);
        let before = rig.engine.snapshot().decks[0].position;
        let (main, _) = rig.run(4.0);
        let after = rig.engine.snapshot().decks[0].position;
        assert!((after - before - 4.0 * 1.02).abs() < 0.01);
        // Splices blur a pure tone, so look for the strongest rather than for all of it.
        let near = |frequency: f64| {
            let around = (-20..=20).map(|step| amount(&main, frequency + f64::from(step) / 2.0));
            around.fold(0.0, f64::max)
        };
        let (moved, kept) = (near(frequency), near(440.0));
        assert!(
            moved > 3.0 * kept,
            "{semitones} semitones: {moved} against {kept}"
        );
    }
}
