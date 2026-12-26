//! What hands do to a mix, and how that is undone.

use crate::rig::{Rig, peak, place, rehearse, steady, tone};
use engine::{
    Band, BeatGrid, Command, DeckCommand::*, DeckId, DeckId::*, Frame, Moment::*, Pace, Snapshot,
    Step, Track, TrackId,
};
use std::sync::{Arc, LazyLock};

const RATE: f64 = 48_000.0;

fn song(id: u64, bpm: f64, first: f64) -> Arc<Track> {
    let frames = (0..(RATE * 60.0) as usize).map(|index| tone(index as f64 / RATE));
    let beats = steady(bpm, first, 60.0).into_iter().map(|beat| beat * RATE);
    let grid = BeatGrid::new(beats.collect::<Vec<_>>());
    Arc::new(Track::new(
        TrackId(id),
        RATE,
        frames.collect::<Vec<_>>(),
        grid,
    ))
}

/// Beats last half a second. A plays alone, B joins it at 4 seconds, A leaves at 10 and another song
/// takes its deck, which plays from 14.
static MIX: LazyLock<Vec<Step>> = LazyLock::new(|| {
    vec![
        Step::Deck(A, Load(song(1, 120.0, 0.0))),
        Step::Deck(B, Load(song(2, 125.0, 0.1))),
        Step::Deck(B, Sync(true)),
        Step::Deck(A, Play(true)),
        Step::Wait(Reaches(A, 4.0)),
        Step::Deck(B, Play(true)),
        Step::Deck(B, Fader(0.5, Pace::Beats(4.0))),
        Step::Wait(Beats(6.0)),
        Step::Deck(A, EqDb(Band::Low, -26.0, Pace::Beats(2.0))),
        Step::Crossfader(1.0, Pace::Beats(4.0)),
        Step::Wait(Reaches(A, 10.0)),
        Step::Deck(A, Play(false)),
        Step::Deck(A, Load(song(3, 120.0, 0.2))),
        Step::Deck(A, Sync(false)),
        Step::Deck(A, EqDb(Band::Low, 0.0, Pace::AT_ONCE)),
        Step::Wait(Beats(8.0)),
        Step::Deck(A, Play(true)),
        Step::Wait(Beats(60.0)),
    ]
});

fn rig() -> Rig {
    let engine = rehearse(RATE, &MIX, 0, 0.0).unwrap();
    Rig { engine, rate: RATE }
}

fn after(seconds: f64) -> Rig {
    let mut rig = rig();
    rig.run(seconds);
    rig
}

fn now(rig: &Rig) -> Snapshot {
    rig.engine.snapshot()
}

/// But for rounding errors.
fn assert_same(rig: &Rig, other: &Rig, about: &str) {
    let (mut one, other) = (place(rig), place(other));
    let near = |one: &mut f64, other: f64| {
        if (*one - other).abs() < 1e-6 {
            *one = other;
        }
    };
    near(&mut one.waited, other.waited);
    near(&mut one.beat, other.beat);
    for (one, other) in one.decks.iter_mut().zip(&other.decks) {
        near(&mut one.position, other.position);
        near(&mut one.tempo, other.tempo);
        for (one, other) in [(&mut one.bpm, other.bpm), (&mut one.beat, other.beat)] {
            if let (Some(one), Some(other)) = (one, other) {
                near(one, other);
            }
        }
    }
    assert_eq!(one, other, "{about}");
}

#[test]
fn a_hand_on_one_deck_leaves_the_mix_going() {
    let (mut straight, mut rig) = (after(5.0), after(5.0));
    assert!(!now(&rig).strays);
    rig.send(A, [TogglePlay]);
    straight.run(1.0);
    rig.run(1.0);
    let (one, other) = (now(&straight), now(&rig));
    assert!(other.strays && !other.paused && !one.strays);
    assert_eq!(other.decks.map(|deck| deck.playing), [false, true]);
    assert_eq!(one.performed, other.performed);
    assert_eq!(one.waited, other.waited);
    // Moments that wait for the stopped song come when they would have, and it stays stopped.
    straight.run(3.5);
    rig.run(3.5);
    let (one, other) = (now(&straight), now(&rig));
    assert_eq!((one.performed, other.performed), (10, 10));
    assert!(!other.decks[0].playing);
    assert_eq!(one.crossfader, other.crossfader);
    // Then the mix says something of that deck, and has it back.
    straight.run(6.0);
    rig.run(6.0);
    assert!(!now(&rig).strays);
    assert_same(&rig, &straight, "");
}

#[test]
fn a_mix_takes_a_deck_back_as_it_plays_it() {
    let (mut straight, mut rig) = (after(1.0), after(1.0));
    // Before its time, and somewhere else.
    rig.send(B, [SeekSeconds(20.0), TogglePlay]);
    rig.run(2.0);
    straight.run(2.0);
    let strayed = now(&rig);
    assert!(strayed.strays && strayed.decks[1].playing);
    assert!(strayed.decks[1].position > 20.0);
    rig.run(3.0);
    straight.run(3.0);
    assert!(!now(&rig).strays);
    assert_same(&rig, &straight, "");
}

/// Played first, it leads, and what is played next is lined up with it. Once the mix plays it, it follows
/// as written, still in step, and only a reset moves the song that is heard.
#[test]
fn a_deck_that_was_started_early_follows_again() {
    let (mut straight, mut rig) = (after(1.0), after(1.0));
    rig.set([Command::Pause]);
    rig.send(B, [TogglePlay]);
    rig.run(1.0);
    rig.set([Command::Resume]);
    rig.run(1.0);
    assert_eq!(now(&rig).decks.map(|deck| deck.synced), [true, false]);
    rig.run(3.0);
    straight.run(4.0);
    assert_eq!(now(&rig).decks.map(|deck| deck.synced), [false, true]);
    assert!(now(&rig).phase_error().unwrap().abs() < 1e-6);
    assert!(now(&rig).strays);
    rig.set([Command::Restore]);
    assert_same(&rig, &straight, "");
}

#[test]
fn a_replaced_song_is_not_told_what_was_for_the_other() {
    let (mut straight, mut rig) = (after(5.0), after(5.0));
    rig.send(A, [Load(song(9, 128.0, 0.0)), TogglePlay]);
    straight.run(4.5);
    rig.run(4.5);
    let strayed = now(&rig);
    assert_eq!(strayed.decks.map(|deck| deck.replaced), [true, false]);
    assert!(now(&straight).decks[0].eq_db[0] < -20.0);
    assert_eq!(strayed.decks[0].eq_db[0], 0.0);
    // What is not about that song goes on.
    assert_eq!(strayed.crossfader, now(&straight).crossfader);
    assert_eq!(strayed.performed, now(&straight).performed);
    // Until the mix loads the next one there.
    straight.run(1.0);
    rig.run(1.0);
    let back = now(&rig);
    assert_eq!(back.decks[0].track, Some(TrackId(3)));
    assert_eq!(back.decks.map(|deck| deck.replaced), [false, false]);
    assert!(!back.decks[0].playing);
    // The other song had followed the one that is gone, and still has its tempo.
    assert!((back.decks[1].bpm.unwrap() - 128.0).abs() < 0.01);
    assert!(back.strays);
    rig.set([Command::Restore]);
    let back = now(&rig);
    assert!(!back.strays && (back.decks[1].bpm.unwrap() - 120.0).abs() < 0.01);
}

/// Until the mix moves it, or it is put back.
#[test]
fn a_slider_stays_where_a_hand_puts_it() {
    let mut rig = after(1.0);
    rig.set([Command::Crossfader(0.2, Pace::AT_ONCE)]);
    rig.run(5.9);
    assert!(now(&rig).strays);
    assert_eq!(now(&rig).crossfader, 0.2);
    rig.run(2.5);
    assert!(!now(&rig).strays);
    assert_eq!(now(&rig).crossfader, 1.0);

    // Put back while the mix is moving it, it goes on with that.
    let (mut straight, mut rig) = (after(5.0), after(5.0));
    rig.send(B, [Fader(0.0, Pace::AT_ONCE)]);
    rig.run(0.5);
    straight.run(0.5);
    rig.set([Command::Restore]);
    assert_same(&rig, &straight, "");
    rig.run(1.0);
    straight.run(1.0);
    assert_same(&rig, &straight, "");

    // Or it is put back by hand.
    rig.send(A, [Filter(0.5, Pace::AT_ONCE)]);
    assert!(now(&rig).strays);
    rig.send(A, [Filter(0.0, Pace::AT_ONCE)]);
    assert!(!now(&rig).strays);
}

/// Everything but the tempo, which the mix keeps time with.
fn hands(random: &mut u64) -> Command {
    let mut below = |limit: u64| {
        *random ^= *random << 13;
        *random ^= *random >> 7;
        *random ^= *random << 17;
        *random % limit
    };
    let id = DeckId::ALL[below(2) as usize];
    let amount = below(11) as f32 / 10.0;
    let command = match below(18) {
        0 => return Command::Crossfader(amount, Pace::Gentle),
        1 => Load(song(9, 128.0, 0.0)),
        2 | 3 => TogglePlay,
        4 => Cue,
        5 => ReleaseCue,
        6 => SeekSeconds(f64::from(amount) * 30.0),
        7 => Loop(Some(f64::from(amount) + 0.5)),
        8 => Loop(None),
        9 => Roll(Some(0.5)),
        10 => Roll(None),
        11 => Grab,
        12 => Drag(f64::from(amount) - 0.5),
        13 => Release,
        14 => JumpBeats(4.0),
        15 => Key(3.0),
        16 => Echo(amount, Pace::Gentle),
        _ => Fader(amount, Pace::AT_ONCE),
    };
    Command::Deck(id, command)
}

/// Whatever hands do, and whether the mix is playing.
#[test]
fn everything_can_be_put_back() {
    for seed in 1..=60_u64 {
        let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let start = 1.0 + (seed % 14) as f64;
        let (mut straight, mut rig) = (after(start), after(start));
        let is_paused = seed % 3 == 0;
        if is_paused {
            straight.set([Command::Pause]);
            rig.set([Command::Pause]);
        }
        for _ in 0..6 {
            rig.set([hands(&mut random)]);
            rig.run(0.1);
            straight.run(0.1);
        }
        rig.set([Command::Restore]);
        assert!(!now(&rig).strays, "{seed}");
        assert_same(&rig, &straight, &format!("{seed}"));
        if is_paused {
            rig.run(0.2);
            assert_eq!(peak(&rig.run(0.5).0), 0.0, "{seed}");
            straight.run(0.7);
            straight.set([Command::Resume]);
            rig.set([Command::Resume]);
        }
        straight.run(3.0);
        rig.run(3.0);
        assert_same(&rig, &straight, &format!("{seed}, later"));
    }
}

/// A deck that a hand has stopped stays so, and one it has started goes on, whatever is done to all.
#[test]
fn all_is_paused_and_played_whatever_hands_have_done() {
    let mut rig = after(5.0);
    rig.send(A, [TogglePlay]);
    rig.run(0.5);
    rig.set([Command::Pause]);
    rig.run(0.5);
    let held = place(&rig);
    assert_eq!(peak(&rig.run(2.0).0), 0.0);
    assert_eq!(place(&rig), held);
    rig.set([Command::Resume]);
    rig.run(0.5);
    let on = now(&rig);
    assert_eq!(on.decks.map(|deck| deck.playing), [false, true]);

    // While all is paused, a deck can be tried without the mix going on.
    rig.set([Command::Pause]);
    rig.run(0.1);
    let before = now(&rig);
    rig.send(B, [TogglePlay]);
    assert!(peak(&rig.run(1.0).0) > 0.1);
    let tried = now(&rig);
    assert!(tried.paused && tried.strays);
    assert_eq!(
        (tried.performed, tried.waited),
        (before.performed, before.waited)
    );
    assert_eq!(tried.decks.map(|deck| deck.playing), [false, true]);
}

/// The mix is in time with the music, not with the clock.
#[test]
fn a_mix_keeps_time_with_a_tempo_set_by_hand() {
    let mut rig = after(1.0);
    rig.send(A, [Tempo(1.25, Pace::AT_ONCE)]);
    // A has 3 seconds to go to where B begins, which are over sooner.
    rig.run(2.39);
    assert!(!now(&rig).decks[1].playing);
    rig.run(0.02);
    let both = now(&rig);
    assert!(both.decks[1].playing && both.strays);
    assert!(both.phase_error().unwrap().abs() < 1e-6);
    rig.run(1.0);
    let before = now(&rig).decks[0].position;
    // Only the tempo has to go back, as the song is where it would be.
    rig.set([Command::Restore]);
    let back = now(&rig);
    assert!(!back.strays);
    assert_eq!(back.decks[0].tempo, 1.0);
    assert!((back.decks[0].position - before).abs() < 1e-3);
}

#[test]
fn putting_a_mix_back_does_not_click() {
    let mut rig = after(6.0);
    rig.send(A, [SeekSeconds(20.13)]);
    let (mut sound, _) = rig.run(0.5);
    rig.set([Command::Restore]);
    sound.extend(rig.run(0.5).0);
    let step = |pair: &[Frame]| (pair[1][0] - pair[0][0]).abs();
    let steepest = sound[4_800..].windows(2).map(step).fold(0.0, f32::max);
    assert!(steepest < 0.05, "{steepest}");
}

/// Without a mix there is nothing to stray from.
#[test]
fn decks_alone_do_not_stray() {
    let mut rig = after(5.0);
    rig.send(A, [TogglePlay]);
    rig.set([Command::DropScore, Command::Settle]);
    rig.run(0.5);
    let left = place(&rig);
    assert!(!left.strays);
    rig.set([Command::Restore]);
    assert_eq!(place(&rig), left);
}
