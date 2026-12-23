use crate::rig::{Rig, peak, steady, tone, track};
use engine::{DeckCommand::*, DeckId::*, Frame, Pace};

const RATE: f64 = 48_000.0;
/// Of a track at 120 beats per minute.
const BEAT: f64 = 0.5;

fn playing(wave: impl Fn(f64) -> Frame) -> Rig {
    let mut rig = Rig::new(RATE);
    let song = track(RATE, 20.0, steady(120.0, 0.0, 20.0), wave);
    rig.send(A, [Load(song), TogglePlay]);
    rig
}

#[test]
fn an_echo_goes_on_quieter_each_beat_after_the_fader_closes() {
    let mut rig = playing(tone);
    rig.run(2.0);
    rig.send(A, [Echo(0.5, Pace::AT_ONCE), Fader(0.0, Pace::AT_ONCE)]);
    rig.run(0.05);
    let beats = (0..4).map(|_| peak(&rig.run(BEAT).0)).collect::<Vec<_>>();
    for pair in beats.windows(2) {
        assert!((pair[1] / pair[0] - 0.5).abs() < 0.05, "{beats:?}");
    }
    rig.send(A, [Echo(0.0, Pace::AT_ONCE)]);
    rig.run(0.1);
    assert_eq!(peak(&rig.run(1.0).0), 0.0);
}

#[test]
fn an_echo_never_builds_up() {
    let mut rig = playing(tone);
    let (dry, _) = rig.run(2.0);
    for amount in [0.5, 0.9, 1.0] {
        rig.send(A, [Echo(amount, Pace::AT_ONCE)]);
        let (wet, _) = rig.run(4.0);
        assert!(peak(&wet) <= peak(&dry) * (1.01 + amount), "{amount}");
    }
}

#[test]
fn an_echo_keeps_the_beat_it_was_turned_up_in() {
    let click = |time: f64| [if time < 0.01 { 0.8 } else { 0.0 }; 2];
    let mut rig = playing(click);
    rig.send(
        A,
        [Echo(0.8, Pace::AT_ONCE), Tempo(1.5, Pace::Seconds(1.0))],
    );
    let (main, _) = rig.run(2.0);
    for beat in 0..4 {
        let at = (f64::from(beat) * BEAT * RATE) as usize;
        assert!(peak(&main[at..at + 480]) > 0.1, "beat {beat}");
        assert!(peak(&main[at + 4_800..at + 9_600]) < 0.01, "beat {beat}");
    }
}

#[test]
fn a_roll_returns_to_where_the_track_would_have_been() {
    let mut rolled = playing(tone);
    let mut plain = playing(tone);
    for rig in [&mut rolled, &mut plain] {
        rig.run(1.0);
    }
    rolled.send(A, [Roll(Some(0.5))]);
    rolled.run(0.7);
    let deck = rolled.engine.snapshot().decks[0];
    assert!(deck.looping.is_some() && deck.position < 1.3);
    // Shorter, it is still the same roll.
    rolled.send(A, [Roll(Some(0.25))]);
    rolled.run(0.4);
    rolled.send(A, [Roll(None)]);
    plain.run(1.1);
    let [rolled, plain] = [rolled, plain].map(|rig| rig.engine.snapshot().decks[0]);
    assert!((rolled.position - plain.position).abs() < 1e-6);
    assert_eq!(rolled.looping, None);
}

#[test]
fn a_roll_leaves_synced_decks_in_step() {
    let mut rig = playing(tone);
    let song = track(RATE, 20.0, steady(126.0, 0.0, 20.0), tone);
    rig.send(B, [Load(song), Sync(true), TogglePlay]);
    rig.run(1.0);
    let apart = |rig: &Rig| {
        let [a, b] = rig.engine.snapshot().decks;
        b.beat.unwrap() - a.beat.unwrap()
    };
    let before = apart(&rig);
    for deck in [A, B] {
        rig.send(deck, [Roll(Some(0.75))]);
        rig.run(1.1);
        rig.send(deck, [Roll(None)]);
        rig.run(0.2);
        assert!((apart(&rig) - before).abs() < 1e-6, "{deck:?}");
    }
}
