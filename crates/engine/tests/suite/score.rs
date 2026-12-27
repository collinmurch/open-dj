use crate::rig::{Rig, steady, tone, track};
use engine::{Command, DeckCommand::*, DeckId::*, Moment::*, Output, Pace, Step};

const RATE: f64 = 48_000.0;
/// The engine acts once in each chunk.
const CHUNK: f64 = 64.0 / RATE;

fn rig(steps: impl IntoIterator<Item = Step>) -> Rig {
    let mut rig = Rig::new(RATE);
    rig.send(
        A,
        [Load(track(RATE, 120.0, steady(120.0, 0.25, 120.0), tone))],
    );
    rig.send(
        B,
        [Load(track(RATE, 120.0, steady(125.0, 0.1, 120.0), tone))],
    );
    perform(&mut rig, steps);
    rig
}

fn perform(rig: &mut Rig, steps: impl IntoIterator<Item = Step>) {
    let output = Output {
        main: &mut [],
        cue: &mut [],
    };
    rig.engine
        .render(steps.into_iter().map(Command::Later), output);
}

#[test]
fn waits_do_not_add_up_their_lateness() {
    // A third of a beat never falls on a chunk.
    let third = || Step::Wait(Beats(1.0 / 3.0));
    let mut rig = rig([Step::Deck(A, Play(true))]
        .into_iter()
        .chain((0..60).map(|_| third()))
        .chain([Step::Deck(A, Play(false))]));
    rig.run(12.0);
    let deck = rig.engine.snapshot().decks[0];
    assert!(!deck.playing);
    assert!((deck.position - 10.0).abs() <= CHUNK, "{}", deck.position);
}

#[test]
fn reaching_a_place_means_its_nearest_beat() {
    let mut rig = rig([
        Step::Deck(A, Play(true)),
        Step::Wait(Reaches(A, 4.1)),
        Step::Deck(B, SeekBeat(9.8)),
        Step::Deck(B, Play(true)),
    ]);
    rig.run(4.2);
    assert!(!rig.engine.snapshot().decks[1].playing);
    rig.run(0.8);
    let [a, b] = rig.engine.snapshot().decks;
    // Beats of A are at 4.25, and of B at 9.7.
    assert!((a.position - 5.0).abs() < 1e-6);
    assert!((b.position - 9.7 - 0.75).abs() <= CHUNK, "{}", b.position);
}

#[test]
fn moves_take_as_long_as_they_are_told() {
    let mut rig = rig([
        Step::Deck(A, Play(true)),
        Step::Deck(A, Fader(0.0, Pace::Beats(8.0))),
        Step::Deck(A, Filter(-1.0, Pace::Seconds(2.0))),
        Step::Bpm(120.0, Pace::Beats(4.0)),
    ]);
    rig.run(1.0);
    let [a, b] = rig.engine.snapshot().decks;
    assert!((a.fader - 0.75).abs() < 0.01, "{}", a.fader);
    assert!((a.filter + 0.5).abs() < 0.01, "{}", a.filter);
    assert!((b.bpm.unwrap() - 122.5).abs() < 0.05, "{:?}", b.bpm);
    // A hand on one control takes it from the score, and leaves the others.
    rig.send(A, [Fader(0.9, Pace::AT_ONCE)]);
    rig.run(1.5);
    let [a, b] = rig.engine.snapshot().decks;
    assert_eq!((a.fader, a.filter), (0.9, -1.0));
    assert!((b.bpm.unwrap() - 120.0).abs() < 1e-6);
}

#[test]
fn dropping_a_score_stops_what_it_was_doing() {
    let mut rig = rig([
        Step::Deck(A, Play(true)),
        Step::Deck(A, Fader(0.0, Pace::Seconds(2.0))),
        Step::Wait(Seconds(1.5)),
        Step::Deck(A, Play(false)),
    ]);
    rig.run(1.0);
    let output = Output {
        main: &mut [],
        cue: &mut [],
    };
    rig.engine
        .render([Command::DropScore, Command::Settle], output);
    rig.run(1.0);
    let snapshot = rig.engine.snapshot();
    assert!(snapshot.decks[0].playing);
    assert!((snapshot.decks[0].fader - 0.5).abs() < 0.01);
    assert_eq!((snapshot.performed, snapshot.to_perform), (0, 0));
}

#[test]
fn loops_keep_the_beat() {
    for looped in [A, B] {
        let mut rig = rig([
            Step::Deck(A, Play(true)),
            Step::Deck(B, Sync(true)),
            Step::Deck(B, Play(true)),
            Step::Wait(Beats(8.0)),
            Step::Deck(looped, Loop(Some(4.0))),
            Step::Wait(Beats(16.0)),
        ]);
        rig.run(8.0);
        for _ in 0..20 {
            rig.run(0.37);
            let snapshot = rig.engine.snapshot();
            assert!(snapshot.phase_error().unwrap().abs() < 1e-6);
            let beat = snapshot.deck(looped).beat.unwrap();
            assert!((7.0..=13.0).contains(&beat), "{beat}");
        }
        // Shorter and shorter, down to a part of a beat, then back in step.
        rig.send(looped, [Loop(Some(1.0))]);
        rig.run(1.0);
        rig.send(looped, [Loop(Some(0.125))]);
        rig.run(1.03);
        rig.send(looped, [Loop(None)]);
        rig.run(1.0);
        let snapshot = rig.engine.snapshot();
        assert_eq!(snapshot.deck(looped).looping, None);
        assert!(snapshot.phase_error().unwrap().abs() < 1e-6);
    }
}

#[test]
fn a_loop_let_go_as_it_comes_round_has_come_round() {
    for late in [-0.005, 0.0, 0.005] {
        let mut rig = rig([
            Step::Deck(A, CueBeat(0.0)),
            Step::Deck(A, Play(true)),
            Step::Wait(Beats(4.0)),
            Step::Deck(A, Loop(Some(4.0))),
            Step::Wait(Beats(8.0 + late)),
            Step::Deck(A, Loop(None)),
        ]);
        rig.run(7.0);
        let position = rig.engine.snapshot().decks[0].position;
        assert!((position - 3.25).abs() < 0.005, "{late}: {position}");
    }
}

/// A tempo is of the whole mix, so it goes on when the song that set it stops on its way there.
#[test]
fn a_tempo_outlasts_the_song_that_led() {
    let mut rig = rig([
        Step::Deck(B, Sync(true)),
        Step::Deck(A, Play(true)),
        Step::Deck(B, Play(true)),
        Step::Bpm(128.0, Pace::Beats(8.0)),
        Step::Wait(Beats(4.0)),
        Step::Deck(A, Play(false)),
    ]);
    rig.run(1.5);
    let snapshot = rig.engine.snapshot();
    assert!(snapshot.phase_error().unwrap().abs() < 1e-6);
    rig.run(3.0);
    let snapshot = rig.engine.snapshot();
    assert_eq!(snapshot.decks.map(|deck| deck.playing), [false, true]);
    assert!((snapshot.decks[1].bpm.unwrap() - 128.0).abs() < 1e-6);
    assert!(!snapshot.easing);
}

/// Nor does it matter if that was on its way already when the other began to follow.
#[test]
fn a_tempo_on_its_way_outlasts_the_song_that_led() {
    let mut rig = rig([
        Step::Deck(A, Play(true)),
        Step::Bpm(128.0, Pace::Beats(8.0)),
        Step::Wait(Beats(2.0)),
        Step::Deck(B, Sync(true)),
        Step::Deck(B, Play(true)),
        Step::Wait(Beats(2.0)),
        Step::Deck(A, Play(false)),
    ]);
    rig.run(4.5);
    let snapshot = rig.engine.snapshot();
    assert_eq!(snapshot.decks.map(|deck| deck.playing), [false, true]);
    assert!((snapshot.decks[1].bpm.unwrap() - 128.0).abs() < 1e-6);
    assert!(!snapshot.easing);
}

/// The other deck was on its way somewhere too, which must not go on where nobody sees it.
#[test]
fn a_hand_on_the_tempo_takes_it_from_both_decks() {
    let mut rig = rig([
        Step::Deck(B, Sync(true)),
        Step::Deck(A, Play(true)),
        Step::Deck(B, Play(true)),
        Step::Bpm(128.0, Pace::Beats(8.0)),
    ]);
    rig.run(1.0);
    rig.send(A, [Tempo(1.0, Pace::AT_ONCE)]);
    rig.run(1.0);
    assert!(!rig.engine.snapshot().easing);
    rig.send(A, [Play(false)]);
    rig.run(5.0);
    assert!((rig.engine.snapshot().decks[1].bpm.unwrap() - 120.0).abs() < 1e-3);
}
