use crate::rig::{Rig, peak, steady, tone, track};
use engine::{Band, Command, DeckCommand::*, DeckId::*, Engine, Frame, Output, Pace};

const RATE: f64 = 48_000.0;

fn playing(wave: fn(f64) -> Frame) -> Rig {
    let mut rig = Rig::new(RATE);
    rig.send(
        A,
        [
            Load(track(44_100.0, 10.0, steady(120.0, 0.0, 10.0), wave)),
            TogglePlay,
        ],
    );
    rig.send(B, [Fader(0.0, Pace::AT_ONCE)]);
    rig
}

#[test]
fn headphones_hear_a_deck_whose_fader_is_down() {
    let mut rig = playing(tone);
    rig.send(A, [Fader(0.0, Pace::AT_ONCE), ToggleMonitor]);
    rig.run(0.2);
    let (main, cue) = rig.run(0.5);
    assert_eq!(peak(&main), 0.0);
    assert!(peak(&cue) > 0.45);
}

#[test]
fn headphones_can_hear_what_the_room_does() {
    let mut rig = playing(tone);
    rig.set([
        Command::HeadphoneMix(1.0, Pace::AT_ONCE),
        Command::Deck(A, Fader(0.5, Pace::AT_ONCE)),
        Command::Deck(A, ToggleMonitor),
    ]);
    rig.run(0.2);
    let (main, cue) = rig.run(0.5);
    assert_eq!(main, cue);
    assert!(peak(&main) > 0.1);
}

#[test]
fn only_the_headphones_hear_their_volume() {
    let mut rig = playing(tone);
    rig.send(A, [ToggleMonitor]);
    rig.run(0.2);
    let (loud, _) = rig.run(0.5);
    rig.set([Command::HeadphoneVolume(0.0, Pace::AT_ONCE)]);
    rig.run(0.2);
    let (main, cue) = rig.run(0.5);
    assert!((peak(&main) - peak(&loud)).abs() < 1e-3);
    assert_eq!(peak(&cue), 0.0);
}

#[test]
fn stereo_survives() {
    let mut rig = playing(|time| [tone(time)[0], 0.0]);
    let (main, _) = rig.run(0.5);
    assert!(main.iter().any(|frame| frame[0].abs() > 0.3));
    assert!(main.iter().all(|frame| frame[1] == 0.0));
}

#[test]
fn every_discontinuity_is_click_free() {
    let mut rig = playing(tone);
    let mut output = rig.run(0.1).0;
    for command in [
        SeekSeconds(3.0021),
        Cue,
        TogglePlay,
        TogglePlay,
        TogglePlay,
        Grab,
        Drag(0.05),
        Release,
        Cue,
        Grab,
        Drag(0.05),
        Release,
        Cue,
        Cue,
        ReleaseCue,
        Fader(0.2, Pace::AT_ONCE),
        Fader(1.0, Pace::Gentle),
        TrimDb(-12.0, Pace::Gentle),
        Tempo(0.9, Pace::Gentle),
        Bend(0.005),
        EqDb(Band::Low, -26.0, Pace::Gentle),
        Filter(-0.5, Pace::AT_ONCE),
        Loop(Some(0.25)),
        Filter(0.5, Pace::Beats(0.1)),
        Loop(None),
        Filter(0.0, Pace::AT_ONCE),
    ] {
        rig.send(A, [command]);
        output.extend(rig.run(0.1).0);
    }
    let steepest = output
        .windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).abs())
        .fold(0.0, f32::max);
    assert!(steepest < 0.03, "jumped by {steepest}");
}

#[test]
fn the_crossfader_leaves_the_other_deck_alone_until_past_the_middle() {
    let level = |position| {
        let mut rig = playing(tone);
        rig.engine.render(
            [Command::Crossfader(position, Pace::AT_ONCE)],
            Output {
                main: &mut [],
                cue: &mut [],
            },
        );
        rig.run(0.2);
        peak(&rig.run(0.5).0)
    };
    let full = level(0.5);
    assert!((full - 0.3536).abs() < 0.01);
    assert!((level(0.0) - full).abs() < 1e-3);
    assert!((level(0.75) - full * 0.707).abs() < 0.01);
    assert!(level(1.0) < 1e-3);
}

#[test]
fn low_band_cuts_bass_and_spares_treble() {
    let level = |frequency: f64| {
        let mut rig = Rig::new(RATE);
        let wave = move |time: f64| [(time * frequency * std::f64::consts::TAU).sin() as f32; 2];
        rig.send(
            A,
            [
                Load(track(RATE, 3.0, vec![], wave)),
                EqDb(Band::Low, -26.0, Pace::AT_ONCE),
                TogglePlay,
            ],
        );
        rig.engine.render(
            [Command::Deck(A, TrimDb(3.0103, Pace::AT_ONCE))],
            Output {
                main: &mut [],
                cue: &mut [],
            },
        );
        rig.run(0.5);
        peak(&rig.run(0.5).0)
    };
    assert!(level(50.0) < 0.07);
    assert!(level(7_900.0) > 0.95);
}

#[test]
fn block_size_does_not_change_the_mix() {
    let render = |block: usize| {
        let mut engine = Engine::new(RATE);
        let load = |bpm| Load(track(44_100.0, 6.0, steady(bpm, 0.1, 6.0), tone));
        let commands = [
            Command::Deck(A, load(120.0)),
            Command::Deck(B, load(127.0)),
            Command::Deck(B, ToggleSync),
            Command::Deck(B, EqDb(Band::Mid, -12.0, Pace::AT_ONCE)),
            Command::Deck(A, TogglePlay),
            Command::Deck(B, TogglePlay),
        ];
        engine.render(
            commands,
            Output {
                main: &mut [],
                cue: &mut [],
            },
        );
        let mut main = vec![Frame::default(); 96_000];
        let mut cue = main.clone();
        for (main, cue) in main.chunks_mut(block).zip(cue.chunks_mut(block)) {
            engine.render([], Output { main, cue });
        }
        main
    };
    let reference = render(512);
    for block in [37, 64, 1_000] {
        assert!(render(block) == reference, "block {block} differs");
    }
}

#[test]
fn a_held_track_sounds_only_while_it_moves() {
    let mut rig = playing(tone);
    rig.run(1.0);
    rig.send(A, [Grab]);
    rig.run(0.2);
    assert!(peak(&rig.run(0.2).0) < 1e-3);
    let before = rig.engine.snapshot().decks[0].position;
    let mut moved = Vec::new();
    for _ in 0..20 {
        rig.send(A, [Drag(-0.01)]);
        moved.extend(rig.run(0.01).0);
    }
    assert!(peak(&moved) > 0.2);
    rig.run(0.2);
    let deck = rig.engine.snapshot().decks[0];
    assert!((before - deck.position - 0.2).abs() < 1e-3);
    rig.send(A, [Release]);
    rig.run(0.2);
    assert!(peak(&rig.run(0.2).0) > 0.3);
}

#[test]
fn changing_the_output_rate_keeps_the_mix() {
    let mut rig = playing(tone);
    rig.run(1.0);
    rig.engine.set_sample_rate(24_000.0);
    rig.rate = 24_000.0;
    let (main, _) = rig.run(1.0);
    assert!((rig.engine.snapshot().decks[0].position - 2.0).abs() < 0.003);
    assert!((peak(&main) - 0.3536).abs() < 0.01);
}

#[test]
fn filter_cuts_one_end_or_the_other() {
    let level = |frequency: f64, amount: f32| {
        let mut rig = Rig::new(RATE);
        let wave = move |time: f64| [(time * frequency * std::f64::consts::TAU).sin() as f32; 2];
        rig.send(
            A,
            [
                Load(track(RATE, 3.0, vec![], wave)),
                Filter(amount, Pace::AT_ONCE),
                TogglePlay,
            ],
        );
        rig.engine.render(
            [Command::Deck(A, TrimDb(3.0103, Pace::AT_ONCE))],
            Output {
                main: &mut [],
                cue: &mut [],
            },
        );
        rig.run(0.5);
        peak(&rig.run(0.5).0)
    };
    assert!(level(100.0, -0.6) > 0.9);
    assert!(level(7_900.0, -0.6) < 0.02);
    assert!(level(100.0, 0.6) < 0.05);
    assert!(level(7_900.0, 0.6) > 0.9);
    assert!((level(7_900.0, 0.0) - 1.0).abs() < 0.01);
}
