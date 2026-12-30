use crate::rig::{Rig, peak, place, rehearse, steady, tone, track};
use engine::{
    Band, Command, DeckCommand::*, DeckId::*, Moment::*, Output, Pace, Step, Timeline, Track,
};
use std::sync::Arc;

const RATE: f64 = 48_000.0;

/// A bit of everything a mix can do. Both songs play at their own speed, so nothing else affects
/// the sound.
fn mix() -> Vec<Step> {
    let song = |beats| track(RATE, 60.0, steady(120.0, beats, 60.0), tone);
    vec![
        Step::Deck(A, Load(song(0.0))),
        Step::Deck(B, Load(song(0.1))),
        Step::Deck(B, Sync(true)),
        Step::Deck(B, EqDb(Band::Low, -26.0, Pace::AT_ONCE)),
        Step::Deck(A, Play(true)),
        Step::Wait(Beats(5.0)),
        Step::Deck(B, Play(true)),
        Step::Deck(B, Fader(0.3, Pace::Beats(20.0))),
        Step::Wait(Beats(4.0)),
        Step::Deck(A, Loop(Some(0.75))),
        Step::Wait(Beats(7.0)),
        Step::Deck(A, Loop(None)),
        Step::Deck(B, Roll(Some(0.5))),
        Step::Wait(Beats(3.0)),
        Step::Deck(B, Roll(None)),
        Step::Crossfader(0.8, Pace::Beats(6.0)),
        Step::Deck(A, Filter(0.4, Pace::Beats(4.0))),
        Step::Wait(Reaches(A, 12.0)),
        Step::Deck(A, Echo(0.6, Pace::AT_ONCE)),
        Step::Deck(A, Play(false)),
        Step::Wait(Beats(3.0)),
        Step::Deck(B, SeekBeat(30.0)),
        Step::Wait(Beats(8.0)),
        Step::Deck(B, Play(false)),
    ]
}

/// Performs from the top until `count` steps are done.
fn played(steps: &[Step], count: usize) -> Rig {
    let mut rig = Rig::new(RATE);
    let later = steps.iter().cloned().map(Command::Later);
    let (main, cue) = (&mut [][..], &mut [][..]);
    rig.engine.render(later, Output { main, cue });
    while rig.engine.snapshot().performed < count as u64 {
        rig.run(64.0 / RATE);
    }
    rig
}

fn rehearsed(steps: &[Step], count: usize) -> Rig {
    let engine = rehearse(RATE, steps, count, 0.0).expect("it gets there");
    Rig { engine, rate: RATE }
}

#[test]
fn a_rehearsed_mix_goes_on_as_if_it_had_been_played() {
    let steps = mix();
    for count in 1..=steps.len() {
        let (mut played, mut rehearsed) = (played(&steps, count), rehearsed(&steps, count));
        // One is a chunk ahead of the other.
        let chunk = 64.0 / RATE;
        rehearsed.run(chunk);
        assert_eq!(place(&rehearsed), place(&played), "after {count} steps");
        let ((one, _), (other, _)) = (rehearsed.run(6.0), played.run(6.0));
        let apart = one.iter().zip(&other);
        let apart = apart.map(|(one, other)| (one[0] - other[0]).abs());
        let apart = apart.fold(0.0, f32::max);
        assert!(apart < 2e-3, "after {count} steps the sound is {apart} off");
        assert_eq!(place(&rehearsed), place(&played), "later, from {count}");
    }
}

#[test]
fn a_rehearsal_can_stop_a_little_before() {
    let steps = mix();
    for count in [18, 20, 23] {
        let mut early = rehearse(RATE, &steps, count, 5.0)
            .map(|engine| Rig { engine, rate: RATE })
            .unwrap();
        assert!(early.engine.snapshot().performed < count as u64);
        early.run(5.0 + 64.0 / RATE);
        let mut there = rehearsed(&steps, count);
        there.run(64.0 / RATE);
        assert_eq!(place(&early), place(&there), "{count}");
    }
    let start = rehearse(RATE, &steps, 6, 5.0).unwrap();
    assert_eq!(start.snapshot().decks[0].position, 0.0);
}

#[test]
fn songs_that_are_over_need_no_sound() {
    let mut steps = mix();
    let whole = rehearsed(&steps, 23);
    let Step::Deck(_, Load(track)) = &mut steps[0] else {
        unreachable!()
    };
    let outline: Track = track.outline();
    assert_eq!((outline.len(), &outline.grid), (track.len(), &track.grid));
    *track = Arc::new(outline);
    assert_eq!(place(&rehearsed(&steps, 23)), place(&whole));
}

#[test]
fn what_never_comes_is_not_waited_for() {
    let song = track(RATE, 10.0, steady(120.0, 0.0, 10.0), tone);
    let steps = [
        Step::Deck(A, Load(song)),
        Step::Wait(Reaches(A, 5.0)),
        Step::Deck(A, Play(true)),
    ];
    assert!(rehearse(RATE, &steps, 3, 0.0).is_none());
}

#[test]
fn one_engine_takes_over_from_another_without_a_click() {
    let steps = mix();
    let mut rig = played(&steps, 7);
    // Not a whole number of chunks.
    rig.run(1.0 + 10.0 / RATE);
    let commands = rig.engine.snapshot().commands;
    let next = rehearsed(&steps, 9);
    let place = next.engine.snapshot().decks[0].position;
    let (main, cue) = (&mut [][..], &mut [][..]);
    let change = Command::Become(Box::new(next.engine));
    rig.engine.render([change], Output { main, cue });
    assert!(rig.engine.take_left().is_none());
    let (main, _) = rig.run(0.1);
    let steepest = main.windows(2).map(|pair| (pair[1][0] - pair[0][0]).abs());
    // A 220 Hz tone at this level on both decks climbs by 0.03.
    assert!(steepest.fold(0.0, f32::max) < 0.04);
    assert!(peak(&main) > 0.1);
    let now = rig.engine.snapshot();
    assert!((now.decks[0].position - place - 0.1).abs() < 0.01);
    assert_eq!(now.commands, commands + 1);
    assert!(rig.engine.take_left().is_some());
    assert!(rig.engine.take_left().is_none());
}

#[test]
fn going_elsewhere_in_a_mix_leaves_the_headphones_alone() {
    let steps = mix();
    let mut rig = played(&steps, 7);
    let next = rehearsed(&steps, 9);
    let commands = [
        Command::Deck(A, ToggleMonitor),
        Command::HeadphoneMix(0.25, Pace::AT_ONCE),
        Command::HeadphoneVolume(0.5, Pace::AT_ONCE),
        Command::Become(Box::new(next.engine)),
    ];
    let (main, cue) = (&mut [][..], &mut [][..]);
    rig.engine.render(commands, Output { main, cue });
    let now = rig.engine.snapshot();
    assert_eq!(now.decks.map(|deck| deck.monitor), [true, false]);
    assert_eq!((now.headphone_mix, now.headphone_volume), (0.25, 0.5));
    assert!(peak(&rig.run(0.5).1) > 0.1);
}

#[test]
fn going_elsewhere_while_paused_waits_there_in_silence() {
    let steps = mix();
    for count in 5..steps.len() {
        let (mut rig, mut there) = (played(&steps, 7), rehearsed(&steps, count));
        let next = rehearsed(&steps, count);
        rig.set([Command::Pause]);
        rig.run(0.5);
        rig.set([Command::Become(Box::new(next.engine))]);
        let held = rig.engine.snapshot();
        assert!(held.paused, "{count}");
        assert_eq!(peak(&rig.run(1.0).0), 0.0, "{count}");
        rig.set([Command::Resume]);
        rig.run(2.0);
        there.run(2.0);
        assert_eq!(place(&rig), place(&there), "{count}");
    }
}

#[test]
fn an_echo_from_long_before_is_still_there() {
    let song = |bpm| track(RATE, 60.0, steady(bpm, 0.0, 60.0), tone);
    let steps = [
        Step::Deck(A, Load(song(120.0))),
        Step::Deck(B, Load(song(100.0))),
        Step::Deck(A, Play(true)),
        Step::Wait(Seconds(3.0)),
        Step::Deck(A, Echo(1.0, Pace::AT_ONCE)),
        Step::Wait(Seconds(0.5)),
        // Its beat is not the one the echo uses.
        Step::Deck(A, Play(false)),
        Step::Deck(B, Fader(0.0, Pace::AT_ONCE)),
        Step::Deck(B, Play(true)),
        Step::Wait(Seconds(12.0)),
    ];
    let (mut played, mut rehearsed) = (played(&steps, 10), rehearsed(&steps, 10));
    rehearsed.run(64.0 / RATE);
    let ((one, _), (other, _)) = (rehearsed.run(2.0), played.run(2.0));
    assert!(peak(&other) > 0.1);
    let apart = one.iter().zip(&other);
    let apart = apart.map(|(one, other)| (one[0] - other[0]).abs());
    assert!(apart.fold(0.0, f32::max) < 2e-3);
}

#[test]
fn a_rehearsal_tells_when_everything_happens() {
    let steps = mix();
    let timeline = Timeline::new(RATE, &steps);
    // Beats last half a second here.
    for (index, expected) in [(0, 0.0), (5, 2.5), (8, 4.5), (13, 9.5), (23, 21.0)] {
        let time = timeline.time(index).unwrap();
        assert!((time - expected).abs() < 0.01, "{index}: {time}");
    }
    let endless = [Step::Deck(A, Play(false)), Step::Wait(Reaches(A, 5.0))];
    let song = track(RATE, 10.0, steady(120.0, 0.0, 10.0), tone);
    let endless = [&[Step::Deck(A, Load(song))][..], &endless].concat();
    let timeline = Timeline::new(RATE, &endless);
    assert_eq!([1, 2].map(|step| timeline.time(step)), [Some(0.0), None]);
}

#[test]
fn every_place_in_a_long_mix_is_as_if_played() {
    let song = track(RATE, 200.0, steady(120.0, 0.0, 200.0), tone);
    let songs = (0..6).flat_map(|index| {
        let deck = [A, B][index % 2];
        let start = [Load(song.clone()), Sync(true), Play(true)];
        let bars = (0..10).flat_map(move |bar| {
            let level = if bar % 2 == 0 { 0.4 } else { 1.0 };
            let moves = [
                Fader(level, Pace::Beats(9.0)),
                Echo(1.0 - level, Pace::Beats(4.0)),
            ];
            let moves = moves.map(|command| Step::Deck(deck, command));
            moves.into_iter().chain([Step::Wait(Seconds(9.7))])
        });
        let start = start.map(|command| Step::Deck(deck, command));
        start.into_iter().chain(bars)
    });
    let steps = songs.collect::<Vec<_>>();
    let timeline = Timeline::new(RATE, &steps);
    for count in (20..steps.len()).step_by(47) {
        let way = timeline.way(count, 0.0).unwrap();
        let mut there = Rig {
            engine: timeline.go(&way, &steps),
            rate: RATE,
        };
        there.run(64.0 / RATE);
        assert_eq!(place(&there), place(&played(&steps, count)), "{count}");
    }
}

#[test]
fn an_echo_left_on_for_long_sounds_the_same() {
    let song = track(RATE, 600.0, steady(120.0, 0.0, 600.0), tone);
    let steps = [
        Step::Deck(A, Load(song)),
        Step::Deck(A, Play(true)),
        Step::Deck(A, Echo(0.5, Pace::AT_ONCE)),
        Step::Wait(Seconds(500.0)),
    ];
    let (mut played, mut there) = (played(&steps, 4), rehearsed(&steps, 4));
    there.run(64.0 / RATE);
    let ((one, _), (other, _)) = (there.run(2.0), played.run(2.0));
    let apart = one.iter().zip(&other);
    let apart = apart.map(|(one, other)| (one[0] - other[0]).abs());
    assert!(apart.fold(0.0, f32::max) < 2e-3);
}

#[test]
fn revising_a_timeline_sounds_exactly_like_starting_over() {
    let original = mix();
    let timeline = Timeline::new(RATE, &original);
    for first in 0..=original.len() {
        let mut steps = original[..first].to_vec();
        steps.extend([
            Step::Wait(Seconds(0.7)),
            Step::Deck(A, Play(true)),
            Step::Wait(Seconds(1.0)),
        ]);
        let revised = timeline.revised(RATE, &steps, first);
        let fresh = Timeline::new(RATE, &steps);
        for i in 0..steps.len() {
            assert_eq!(revised.time(i), fresh.time(i));
        }
        let audio = |timeline: &Timeline| {
            let way = timeline.way(steps.len(), 0.25).unwrap();
            let mut rig = Rig {
                engine: timeline.go(&way, &steps),
                rate: RATE,
            };
            rig.run(0.5)
        };
        assert!(audio(&revised) == audio(&fresh), "edit at {first}");
    }
}

#[test]
fn repeated_edits_survive_respaced_marks_and_a_new_device_rate() {
    let wait = Step::Wait(Seconds(1.25));
    let mut steps = vec![wait.clone(); 1_100];
    let mut timeline = Timeline::new(RATE, &steps);
    for (first, length, rate) in [
        (1080, 1400, RATE),
        (400, 460, RATE),
        (432, 1200, 44_100.0),
        (1180, 1210, 44_100.0),
    ] {
        steps.truncate(first);
        steps.push(Step::Wait(Seconds(0.123)));
        steps.resize(length, wait.clone());
        timeline = timeline.revised(rate, &steps, first);
        let fresh = Timeline::new(rate, &steps);
        for i in 0..steps.len() {
            assert_eq!(timeline.time(i), fresh.time(i));
        }
        for count in [0, first, length] {
            let revised = timeline.way(count, 0.0).unwrap();
            let expected = fresh.way(count, 0.0).unwrap();
            assert_eq!(
                timeline.go(&revised, &steps).snapshot().performed,
                fresh.go(&expected, &steps).snapshot().performed
            );
        }
    }
}
