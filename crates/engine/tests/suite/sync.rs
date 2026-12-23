use crate::rig::{Rig, steady, track};
use engine::{DeckCommand::*, DeckId::*, Pace};

const ONE_SAMPLE: f64 = 1.0 / 48_000.0;
/// Playheads advance a whole chunk at a time.
const ONE_CHUNK: f64 = 64.0 / 4_000.0;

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
    rig.send(A, [Tempo(1.06, Pace::AT_ONCE)]);
    rig.run(10.0);
    let snapshot = rig.engine.snapshot();
    assert!((snapshot.decks[1].bpm.unwrap() - 127.2).abs() < 1e-3);
    assert!(error_seconds(&rig) < ONE_SAMPLE);
}

#[test]
fn keeps_a_deliberate_bend() {
    let mut rig = synced(steady(120.0, 0.0, 90.0), steady(120.0, 0.0, 90.0), 90.0);
    for _ in 0..50 {
        rig.send(B, [Bend(0.001)]);
        rig.run(0.02);
    }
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

/// Both decks playing in sync; `touch` one of them and see how far the other strays.
fn strays(touched: engine::DeckId, touch: impl Fn(&mut Rig)) -> f64 {
    let mut rig = synced(steady(120.0, 0.0, 90.0), steady(125.0, 0.0, 90.0), 90.0);
    rig.run(20.0);
    let other = touched.other();
    let before = *rig.engine.snapshot().deck(other);
    let start = rig.engine.snapshot().frames;
    touch(&mut rig);
    rig.run(0.5);
    assert!(error_seconds(&rig) < ONE_SAMPLE);
    let elapsed = (rig.engine.snapshot().frames - start) as f64 / rig.rate;
    let after = *rig.engine.snapshot().deck(other);
    (after.position - before.position - elapsed * before.tempo).abs()
}

#[test]
fn moving_one_deck_never_disturbs_the_other() {
    for touched in [A, B] {
        assert!(strays(touched, |rig| rig.send(touched, [SeekSeconds(33.33)])) < ONE_CHUNK);
        assert!(strays(touched, |rig| rig.send(touched, [JumpBeats(4.0)])) < ONE_CHUNK);
        assert!(
            strays(touched, |rig| {
                rig.send(touched, [Grab]);
                for _ in 0..30 {
                    rig.send(touched, [Drag(0.031)]);
                    rig.run(0.016);
                }
                rig.send(touched, [Release]);
            }) < ONE_CHUNK
        );
    }
}

#[test]
fn whichever_deck_plays_alone_leads() {
    let mut rig = synced(steady(120.0, 0.0, 90.0), steady(125.0, 0.0, 90.0), 90.0);
    let tempo = rig.engine.snapshot().decks[1].tempo;
    let next = track(1_000.0, 90.0, steady(100.0, 0.0, 90.0), silent);
    rig.send(A, [TogglePlay, Load(next)]);
    rig.run(1.0);
    let snapshot = rig.engine.snapshot();
    assert_eq!(snapshot.decks.map(|deck| deck.synced), [true, false]);
    assert!((snapshot.decks[1].tempo - tempo).abs() < 1e-9);
    assert!((snapshot.decks[0].bpm.unwrap() - 120.0).abs() < 1e-6);
    rig.send(A, [TogglePlay]);
    rig.run(1.0);
    assert!((rig.engine.snapshot().decks[1].tempo - tempo).abs() < 1e-9);
    assert!(error_seconds(&rig) < ONE_SAMPLE);
}

#[test]
fn half_and_double_time_meet() {
    for (a, b, expected) in [(174.0, 88.0, 87.0), (88.0, 174.0, 176.0)] {
        let mut rig = synced(steady(a, 0.0, 90.0), steady(b, 0.0, 90.0), 90.0);
        rig.run(10.0);
        assert!((rig.engine.snapshot().decks[1].bpm.unwrap() - expected).abs() < 1e-6);
        assert!(error_seconds(&rig) < ONE_SAMPLE);
    }
}

#[test]
fn changing_the_followers_tempo_releases_it() {
    let mut rig = synced(steady(120.0, 0.0, 90.0), steady(125.0, 0.0, 90.0), 90.0);
    rig.send(B, [Tempo(1.1, Pace::AT_ONCE)]);
    rig.run(1.0);
    let deck = rig.engine.snapshot().decks[1];
    assert!(!deck.synced);
    assert!((deck.tempo - 1.1).abs() < 1e-9);
}
