use crate::rig::{Rig, rehearse, steady, tone, track};
use engine::{
    Band, Command, DeckCommand::*, DeckId::*, Frame, Moment, Output, Pace, Step, Timeline,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    static HEAP_CALLS: Cell<usize> = const { Cell::new(0) };
    static HEAP_BYTES: Cell<isize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: defers to `System`; counting touches only const-initialised thread locals.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HEAP_CALLS.set(HEAP_CALLS.get() + 1);
        HEAP_BYTES.set(HEAP_BYTES.get() + layout.size() as isize);
        // SAFETY: the caller upholds the contract of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        HEAP_CALLS.set(HEAP_CALLS.get() + 1);
        HEAP_BYTES.set(HEAP_BYTES.get() - layout.size() as isize);
        // SAFETY: the caller upholds the contract of `dealloc`.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn rendering_never_touches_the_heap() {
    let mut rig = Rig::new(48_000.0);
    let tracks =
        [120.0, 126.0, 131.0, 90.0].map(|bpm| track(44_100.0, 5.0, steady(bpm, 0.2, 5.0), tone));
    let [first, second, third, fourth] = tracks.clone();
    let (mut main, mut cue) = ([Frame::default(); 512], [Frame::default(); 512]);

    let steps = [
        Step::Deck(A, Load(tracks[0].clone())),
        Step::Deck(B, Load(tracks[1].clone())),
        Step::Deck(A, Play(true)),
        Step::Deck(B, Play(true)),
        Step::Wait(Moment::Seconds(0.02)),
        Step::Deck(A, Play(true)),
        Step::Deck(B, Load(tracks[2].clone())),
        Step::Wait(Moment::Seconds(9.0)),
    ];
    let next = rehearse(48_000.0, &steps, 0, 0.0).unwrap();
    let next = Command::Become(Box::new(next));

    let before = HEAP_CALLS.get();
    rig.send(A, [Load(first), TogglePlay, ToggleMonitor]);
    rig.send(B, [Load(second), ToggleSync, TogglePlay]);
    for command in [
        EqDb(Band::Low, -20.0, Pace::AT_ONCE),
        EqDb(Band::Low, 0.0, Pace::Gentle),
        Fader(0.5, Pace::Beats(1.0)),
        TrimDb(3.0, Pace::Gentle),
        Tempo(1.05, Pace::Gentle),
        Bpm(126.0, Pace::Seconds(0.1)),
        Filter(-0.5, Pace::Gentle),
        Loop(Some(0.25)),
        Roll(Some(0.125)),
        Key(5.0),
        Echo(0.8, Pace::Gentle),
        Roll(None),
        Bend(0.005),
        SeekSeconds(2.0),
        Load(third),
        TogglePlay,
        Cue,
        Cue,
        ReleaseCue,
    ] {
        rig.send(B, [command]);
        for _ in 0..20 {
            rig.engine.render(
                [],
                Output {
                    main: &mut main,
                    cue: &mut cue,
                },
            );
        }
        std::hint::black_box(rig.engine.snapshot());
    }
    let score = [
        Step::Deck(B, Fader(0.5, Pace::AT_ONCE)),
        Step::Wait(Moment::Beats(1.0)),
        Step::Deck(B, Load(fourth)),
        Step::Crossfader(0.2, Pace::Beats(2.0)),
        Step::Wait(Moment::Seconds(9.0)),
    ];
    rig.engine.render(
        score.map(Command::Later),
        Output {
            main: &mut [],
            cue: &mut [],
        },
    );
    for _ in 0..200 {
        rig.engine.render(
            [],
            Output {
                main: &mut main,
                cue: &mut cue,
            },
        );
    }
    assert_eq!(rig.engine.snapshot().to_perform, 1);
    rig.engine.render(
        [Command::Pause, Command::Resume, Command::DropScore],
        Output {
            main: &mut [],
            cue: &mut [],
        },
    );
    // One with a mix that hands stray from, and then with that put away while the last is still fading.
    let strayed = [
        Command::Deck(A, TogglePlay),
        Command::Deck(B, Load(tracks[0].clone())),
        Command::Crossfader(0.9, Pace::Gentle),
    ];
    let mut render = |commands: &mut dyn Iterator<Item = Command>| {
        let (main, cue) = (&mut main, &mut cue);
        rig.engine.render(commands, Output { main, cue });
        rig.engine.snapshot()
    };
    render(&mut [next].into_iter());
    assert!(render(&mut strayed.into_iter()).strays);
    render(&mut [Command::DropScore].into_iter());
    (0..4).for_each(|_| {
        render(&mut [].into_iter());
    });
    let left = rig.engine.take_left();
    assert_eq!(HEAP_CALLS.get() - before, 0);
    assert!(left.is_some());
    drop(tracks);
}

/// Twelve hours, with as much going on as in a busy mix.
#[test]
fn the_timeline_of_the_longest_mix_is_small() {
    let song = track(48_000.0, 400.0, steady(124.0, 0.1, 400.0), |_| [0.0; 2]);
    let songs = (0..144).flat_map(|index| {
        let deck = [A, B][index % 2];
        let start = [Load(song.clone()), Sync(true), Play(true)];
        let moves = (0..75).flat_map(move |index| {
            let level = Fader(f32::from(index % 2 == 0), Pace::Seconds(3.0));
            [Step::Deck(deck, level), Step::Wait(Moment::Seconds(4.0))]
        });
        let start = start.map(|command| Step::Deck(deck, command));
        start.into_iter().chain(moves)
    });
    let steps = songs.collect::<Vec<_>>();
    let before = HEAP_BYTES.get();
    let timeline = Timeline::new(48_000.0, &steps);
    let bytes = HEAP_BYTES.get() - before;
    assert!(timeline.time(steps.len() - 1).unwrap() > 43_000.0);
    assert!(bytes < 300_000, "{bytes}");
}
