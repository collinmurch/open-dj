use crate::rig::{Rig, steady, tone, track};
use engine::{Band, DeckCommand::*, DeckId::*, Frame, Output};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local!(static HEAP_CALLS: Cell<usize> = const { Cell::new(0) });

struct Counting;

// SAFETY: defers to `System`; counting touches only a const-initialised thread local.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HEAP_CALLS.set(HEAP_CALLS.get() + 1);
        // SAFETY: the caller upholds the contract of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        HEAP_CALLS.set(HEAP_CALLS.get() + 1);
        // SAFETY: the caller upholds the contract of `dealloc`.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn rendering_never_touches_the_heap() {
    let mut rig = Rig::new(48_000.0);
    let tracks = [120.0, 126.0, 131.0].map(|bpm| track(44_100.0, 5.0, steady(bpm, 0.2, 5.0), tone));
    let [first, second, third] = tracks.clone();
    let (mut main, mut cue) = ([Frame::default(); 512], [Frame::default(); 512]);

    let before = HEAP_CALLS.get();
    rig.send(A, [Load(first), TogglePlay, ToggleMonitor]);
    rig.send(B, [Load(second), ToggleSync, TogglePlay]);
    for command in [
        EqDb(Band::Low, -20.0),
        EaseEqDb(Band::Low, 0.0),
        EaseFader(0.5),
        EaseTrimDb(3.0),
        EaseTempo(1.05),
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
    assert_eq!(HEAP_CALLS.get() - before, 0);
    drop(tracks);
}
