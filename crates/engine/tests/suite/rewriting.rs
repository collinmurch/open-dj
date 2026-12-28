//! A score that is changed while it is performed.

use crate::rig::{Rig, place, rehearse, steady, tone, track};
use engine::{Command, DeckCommand::*, DeckId::*, Frame, Moment::*, Pace, Step, Track, TrackId};
use std::sync::Arc;

const RATE: f64 = 48_000.0;
/// How many steps there are before the moment at 8 beats.
const BEFORE: usize = 6;

fn song(id: u64) -> Arc<Track> {
    let song = track(RATE, 30.0, steady(120.0, 0.0, 30.0), tone);
    let grid = song.grid.clone();
    Arc::new(Track::new(TrackId(id), RATE, song.frames(), grid))
}

/// B comes in at 4 beats, and at 8 the fader of A goes `to` somewhere, `over` so many beats.
fn steps(songs: &[Arc<Track>; 2], to: f32, over: f64) -> Vec<Step> {
    vec![
        Step::Deck(A, Load(songs[0].clone())),
        Step::Deck(B, Load(songs[1].clone())),
        Step::Deck(A, Play(true)),
        Step::Wait(Beats(4.0)),
        Step::Deck(B, Play(true)),
        Step::Event,
        Step::Wait(Beats(4.0)),
        Step::Deck(A, Fader(to, Pace::Beats(over))),
        Step::Wait(Beats(4.0)),
        Step::Deck(B, Play(false)),
        Step::Wait(Beats(60.0)),
    ]
}

/// What is heard in 5 seconds of `before`, which after `seconds` becomes `after` from a step on. The new
/// steps come a little later than the news of them.
fn rewritten(before: &[Step], after: &[Step], from: usize, seconds: f64) -> (Rig, Vec<Frame>) {
    const LATER: f64 = 0.05;

    let mut rig = Rig {
        engine: rehearse(RATE, before, 0, 0.0).unwrap(),
        rate: RATE,
    };
    let (mut heard, _) = rig.run(seconds);
    rig.set([Command::Rewrite(from as u64)]);
    heard.extend(rig.run(LATER).0);
    rig.set(after[from..].iter().cloned().map(Command::Later));
    heard.extend(rig.run(5.0 - seconds - LATER).0);
    (rig, heard)
}

#[test]
fn what_is_still_to_come_goes_as_if_it_had_been_written_so() {
    let songs = [song(1), song(2)];
    let (before, after) = (steps(&songs, 0.0, 0.0), steps(&songs, 0.5, 2.0));
    let (straight, expected) = rewritten(&after, &after, after.len(), 1.0);
    // With a moment left to wait for, and with nothing at all until the new steps come.
    for from in [BEFORE + 1, BEFORE] {
        let (rig, heard) = rewritten(&before, &after, from, 3.0);
        assert!(heard == expected, "from step {from}");
        assert_eq!(place(&rig), place(&straight));
        assert!(!rig.engine.snapshot().strays);
    }
}

#[test]
fn hands_have_as_much_of_a_say_as_before() {
    let songs = [song(1), song(2)];
    let mut rig = Rig {
        engine: rehearse(RATE, &steps(&songs, 0.0, 0.0), 0, 0.0).unwrap(),
        rate: RATE,
    };
    rig.run(3.0);
    rig.send(B, [TogglePlay]);
    rig.set([Command::Rewrite(BEFORE as u64)]);
    rig.run(0.5);
    let now = rig.engine.snapshot();
    assert!(now.strays && !now.decks[1].playing);
    rig.set([Command::Restore]);
    assert!(rig.engine.snapshot().decks[1].playing);
}

#[test]
fn what_has_been_performed_stays_and_is_told() {
    let songs = [song(1), song(2)];
    let mut rig = Rig {
        engine: rehearse(RATE, &steps(&songs, 0.0, 0.0), 0, 0.0).unwrap(),
        rate: RATE,
    };
    rig.run(4.5);
    rig.set([Command::Rewrite(BEFORE as u64)]);
    let now = rig.engine.snapshot();
    assert_eq!((now.performed, now.to_perform), (BEFORE as u64 + 2, 0));
}
