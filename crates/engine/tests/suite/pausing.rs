use crate::rig::{Rig, peak, place, steady, tone, track};
use engine::{Band, Command, DeckCommand::*, DeckId::*, Frame, Moment::*, Pace, Step};

const RATE: f64 = 48_000.0;

fn rig() -> Rig {
    let mut rig = Rig::new(RATE);
    rig.send(
        A,
        [Load(track(RATE, 60.0, steady(120.0, 0.25, 60.0), tone))],
    );
    rig.send(B, [Load(track(RATE, 60.0, steady(125.0, 0.1, 60.0), tone))]);
    rig
}

/// Synced decks, with a score that has a move, a wait and a stop under way.
fn mixing() -> Rig {
    let mut rig = rig();
    let steps = [
        Step::Deck(B, Sync(true)),
        Step::Deck(A, Play(true)),
        Step::Deck(B, Play(true)),
        Step::Deck(A, EqDb(Band::Low, -26.0, Pace::Beats(4.0))),
        Step::Deck(A, Bpm(126.0, Pace::Beats(6.0))),
        Step::Crossfader(1.0, Pace::Seconds(3.0)),
        Step::Wait(Beats(5.0)),
        Step::Deck(A, Play(false)),
    ];
    rig.set(steps.map(Command::Later));
    rig
}

#[test]
fn a_pause_changes_nothing_that_comes_after_it() {
    let (mut straight, mut paused) = (mixing(), mixing());
    straight.run(1.0);
    paused.run(1.0);
    paused.set([Command::Pause]);
    paused.run(0.1);
    let held = paused.engine.snapshot();
    let (main, cue) = paused.run(5.0);
    assert_eq!((peak(&main), peak(&cue)), (0.0, 0.0));
    let later = paused.engine.snapshot();
    assert!(later.paused && !later.easing);
    assert_eq!(later.decks.map(|deck| deck.playing), [false, false]);
    assert_eq!(later.decks.map(|deck| deck.resumes), [true, true]);
    assert_eq!(later.crossfader, held.crossfader);
    assert_eq!(later.waited, held.waited);
    assert_eq!(later.decks[0].eq_db, held.decks[0].eq_db);
    // Again, it does not forget what is to go on.
    paused.set([Command::Pause, Command::Resume]);
    for seconds in [0.5, 2.0] {
        straight.run(seconds);
        paused.run(seconds);
        let (one, other) = (straight.engine.snapshot(), paused.engine.snapshot());
        assert!(!other.paused);
        assert_eq!(one.performed, other.performed);
        assert!((one.crossfader - other.crossfader).abs() < 1e-3);
        for (one, other) in one.decks.iter().zip(&other.decks) {
            assert_eq!(one.playing, other.playing);
            assert!(!other.resumes);
            assert!((one.position - other.position).abs() < 0.003);
            assert!((one.tempo - other.tempo).abs() < 1e-3);
        }
        let error = other.phase_error().unwrap();
        assert!(error.abs() < 1e-6 || !other.decks[0].playing, "{error}");
    }
    assert!(!paused.engine.snapshot().decks[0].playing);
}

#[test]
fn only_what_was_paused_goes_on() {
    let mut rig = rig();
    rig.send(A, [Play(true)]);
    rig.run(1.0);
    rig.set([Command::Pause]);
    rig.run(0.5);
    rig.set([Command::Resume]);
    rig.run(0.5);
    let [a, b] = rig.engine.snapshot().decks;
    assert_eq!((a.playing, b.playing), (true, false));

    // One started by hand meanwhile is all that the next pause is about.
    rig.set([Command::Pause]);
    rig.send(B, [Play(true)]);
    rig.run(0.5);
    let [a, b] = rig.engine.snapshot().decks;
    assert_eq!((a.playing, a.resumes, b.playing), (false, true, true));
    rig.set([Command::Pause, Command::Resume]);
    rig.run(0.5);
    let [a, b] = rig.engine.snapshot().decks;
    assert_eq!((a.playing, b.playing), (false, true));

    // Another track is not what was paused.
    rig.set([Command::Pause]);
    rig.send(B, [Load(track(RATE, 9.0, Vec::new(), tone))]);
    rig.set([Command::Resume]);
    rig.run(0.5);
    assert!(!rig.engine.snapshot().decks[1].playing);
}

#[test]
fn a_pause_silences_an_echo_without_a_click() {
    let mut rig = rig();
    rig.send(A, [Echo(1.0, Pace::AT_ONCE), Play(true)]);
    rig.run(2.0);
    rig.send(A, [Play(false)]);
    let (ringing, _) = rig.run(0.5);
    assert!(peak(&ringing) > 0.1);
    rig.set([Command::Pause]);
    let (mut sound, _) = rig.run(0.2);
    assert_eq!(peak(&sound[4_800..]), 0.0);
    rig.set([Command::Resume]);
    let (after, _) = rig.run(0.5);
    assert!(peak(&after) > 0.1);
    sound.extend(after);
    let step = |pair: &[Frame]| (pair[1][0] - pair[0][0]).abs();
    let steepest = sound.windows(2).map(step).fold(0.0, f32::max);
    assert!(steepest < 0.05, "{steepest}");
}

#[test]
fn hands_still_work_while_all_is_paused() {
    let mut rig = mixing();
    rig.run(1.0);
    rig.set([Command::Pause]);
    rig.send(A, [Fader(0.3, Pace::Gentle), SeekSeconds(20.0)]);
    rig.run(1.0);
    let paused = rig.engine.snapshot();
    assert_eq!(paused.decks[0].fader, 0.3);
    assert!((paused.decks[0].position - 20.0).abs() < 1e-6);
    // Without its score, what is paused still goes on.
    rig.set([Command::DropScore, Command::Settle]);
    rig.run(0.1);
    assert!(!rig.engine.snapshot().paused);
    rig.set([Command::Resume]);
    rig.run(1.0);
    let after = rig.engine.snapshot();
    assert_eq!(after.decks.map(|deck| deck.playing), [true, true]);
    assert_eq!(after.crossfader, paused.crossfader);
}

/// Whatever a mix does, stopped at any time by any hand, it does nothing until it is played again.
#[test]
fn a_mix_and_its_decks_stop_and_go_as_one() {
    let stops = [
        (Command::Pause, Command::Resume),
        (Command::Deck(A, TogglePlay), Command::Deck(A, TogglePlay)),
        (Command::Deck(A, TogglePlay), Command::Deck(B, TogglePlay)),
        (Command::Deck(B, TogglePlay), Command::Resume),
        (Command::Deck(B, Play(false)), Command::Deck(A, Play(true))),
    ];
    for (index, (stop, go)) in stops.into_iter().enumerate() {
        let (mut straight, mut paused) = (mixing(), mixing());
        straight.run(1.0);
        paused.run(1.0);
        paused.set([stop]);
        paused.run(0.5);
        let held = place(&paused);
        assert!(held.paused && !held.easing, "{index}");
        assert_eq!(held.decks.map(|deck| deck.playing), [false; 2], "{index}");
        assert_eq!(held.decks.map(|deck| deck.resumes), [true; 2], "{index}");
        let (main, _) = paused.run(5.0);
        assert_eq!(peak(&main), 0.0, "{index}");
        assert_eq!(place(&paused), held, "{index}");
        paused.set([go]);
        straight.run(3.0);
        paused.run(3.0);
        assert_eq!(place(&paused), place(&straight), "{index}");
    }
}

/// What a hand puts on a deck, or where, is what goes on.
#[test]
fn no_hand_takes_a_deck_out_of_a_mix() {
    let other = || track(RATE, 30.0, steady(120.0, 0.0, 30.0), tone);
    for (index, command) in [Cue, Load(other())].into_iter().enumerate() {
        for is_paused in [false, true] {
            let mut rig = mixing();
            rig.run(1.0);
            if is_paused {
                rig.set([Command::Pause]);
            }
            rig.send(A, [command.clone(), ReleaseCue]);
            rig.run(0.5);
            let held = place(&rig);
            assert!(held.paused && held.decks[0].resumes, "{index}, {is_paused}");
            rig.run(3.0);
            assert_eq!(place(&rig), held, "{index}, {is_paused}");
            rig.send(A, [TogglePlay]);
            rig.run(0.5);
            let after = rig.engine.snapshot();
            assert!(!after.paused);
            assert_eq!(after.decks.map(|deck| deck.playing), [true; 2]);
        }
    }
}

#[test]
fn a_song_is_paused_even_if_it_is_the_last_thing_a_mix_does() {
    let mut rig = rig();
    let steps = [
        Step::Deck(A, Play(true)),
        Step::Deck(A, Fader(0.0, Pace::Seconds(4.0))),
    ];
    rig.set(steps.map(Command::Later));
    rig.run(1.0);
    rig.send(A, [TogglePlay]);
    rig.run(0.5);
    let held = place(&rig);
    rig.run(5.0);
    assert_eq!(place(&rig), held);
    // Once the mix is put away, a deck is only a deck.
    rig.set([Command::DropScore, Command::Settle]);
    rig.send(B, [TogglePlay]);
    rig.run(0.5);
    rig.send(B, [TogglePlay]);
    rig.run(0.5);
    let after = rig.engine.snapshot();
    assert!(!after.paused);
    assert!(!after.decks[1].playing && !after.decks[1].resumes);
}
