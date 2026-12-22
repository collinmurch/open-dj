use crate::rig::{Rig, steady, track};
use engine::{DeckCommand::*, DeckId::*};

const ONE_SAMPLE: f64 = 1.0 / 48_000.0;

fn silent(_: f64) -> engine::Frame {
    [0.0; 2]
}

fn synced(beats_a: Vec<f64>, beats_b: Vec<f64>, seconds: f64) -> Rig {
    let mut rig = Rig::new(4_000.0);
    rig.send(
        A,
        [Load(track(1_000.0, seconds, beats_a, silent)), TogglePlay],
    );
    rig.run(1.3);
    rig.send(
        B,
        [
            Load(track(1_000.0, seconds, beats_b, silent)),
            ToggleSync,
            TogglePlay,
        ],
    );
    rig.run(0.1);
    rig
}

fn error_seconds(rig: &Rig) -> f64 {
    let snapshot = rig.engine.snapshot();
    let beats_per_second = snapshot.decks[0].bpm.unwrap() / 60.0;
    snapshot.phase_error().unwrap().abs() / beats_per_second
}

#[test]
fn stays_within_one_sample_for_an_hour() {
    let length = 4_200.0;
    let mut rig = synced(
        steady(128.0, 0.31, length),
        steady(123.45, 0.77, length),
        length,
    );
    for _ in 0..60 {
        rig.run(60.0);
        assert!(error_seconds(&rig) < ONE_SAMPLE);
    }
}

#[test]
fn follows_a_leader_whose_tempo_wanders() {
    let mut time = 0.2;
    let wandering = std::iter::from_fn(|| {
        time += 0.47 + 0.03 * f64::sin(time / 3.0);
        (time < 120.0).then_some(time)
    });
    let mut rig = synced(wandering.collect(), steady(126.0, 0.5, 200.0), 200.0);
    for _ in 0..90 {
        rig.run(1.0);
        assert!(rig.engine.snapshot().phase_error().unwrap().abs() < 1e-6);
    }
}

#[test]
fn follows_the_leaders_tempo_control() {
    let mut rig = synced(steady(120.0, 0.0, 90.0), steady(125.0, 0.0, 90.0), 90.0);
    rig.send(A, [Tempo(1.06)]);
    rig.run(10.0);
    let snapshot = rig.engine.snapshot();
    assert!((snapshot.decks[1].bpm.unwrap() - 127.2).abs() < 1e-3);
    assert!(error_seconds(&rig) < ONE_SAMPLE);
}

#[test]
fn keeps_a_deliberate_nudge() {
    let mut rig = synced(steady(120.0, 0.0, 90.0), steady(120.0, 0.0, 90.0), 90.0);
    rig.send(B, [Nudge(0.05)]);
    rig.run(1.0);
    rig.send(B, [Nudge(0.0)]);
    rig.run(20.0);
    assert!((rig.engine.snapshot().phase_error().unwrap() - 0.1).abs() < 1e-3);
}

#[test]
fn reversing_sync_leaves_one_follower() {
    let mut rig = synced(steady(120.0, 0.0, 90.0), steady(125.0, 0.0, 90.0), 90.0);
    rig.send(A, [ToggleSync]);
    rig.run(1.0);
    let snapshot = rig.engine.snapshot();
    assert_eq!(snapshot.decks.map(|deck| deck.synced), [true, false]);
    assert!(error_seconds(&rig) < ONE_SAMPLE);
}

#[test]
fn seeking_either_deck_realigns() {
    let mut rig = synced(steady(120.0, 0.0, 90.0), steady(125.0, 0.0, 90.0), 90.0);
    for (deck, seconds) in [(A, 33.33), (B, 12.34)] {
        rig.send(deck, [SeekSeconds(seconds)]);
        rig.run(0.5);
        assert!(error_seconds(&rig) < ONE_SAMPLE);
    }
}
