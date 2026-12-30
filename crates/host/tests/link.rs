use engine::{
    Command, DeckCommand, DeckId, Engine, Frame, Moment, Output, Pace, Step, Timeline, Track,
    TrackId,
};
use host::{Renderer, Unresponsive, link};
use std::sync::Arc;

fn track(id: u64) -> Arc<Track> {
    let frames = vec![[0.1; 2]; 48_000];
    Arc::new(Track::new(TrackId(id), 48_000.0, frames, None))
}

/// An engine that has performed `count` of `steps`.
fn rehearsed(steps: &[Step], count: usize) -> Engine {
    let timeline = Timeline::new(48_000.0, steps);
    timeline.go(&timeline.way(count, 0.0).unwrap(), steps)
}

fn render(renderer: &mut Renderer) {
    let (mut main, mut cue) = ([Frame::default(); 512], [Frame::default(); 512]);
    renderer.render(Output {
        main: &mut main,
        cue: &mut cue,
    });
}

#[test]
fn settles_once_the_engine_has_seen_every_command() {
    let (mut remote, mut renderer) = link(48_000.0);
    assert!(remote.is_settled());
    remote
        .send(Command::Crossfader(0.2, Pace::AT_ONCE))
        .unwrap();
    assert!(!remote.is_settled());
    render(&mut renderer);
    assert!(remote.is_settled());
    assert_eq!(remote.snapshot().crossfader, 0.2);
}

#[test]
fn replaced_tracks_are_freed_on_the_interface_side() {
    let (mut remote, mut renderer) = link(48_000.0);
    let first = track(1);
    let watch = Arc::downgrade(&first);
    let load = |track| Command::Deck(DeckId::A, DeckCommand::Load(track));
    remote.send(load(first)).unwrap();
    render(&mut renderer);
    remote.send(load(track(2))).unwrap();
    render(&mut renderer);
    assert!(watch.upgrade().is_some());
    remote.snapshot();
    assert!(watch.upgrade().is_none());
}

#[test]
fn engines_that_were_taken_over_from_are_freed_on_the_interface_side() {
    let (mut remote, mut renderer) = link(48_000.0);
    let song = track(1);
    let watch = Arc::downgrade(&song);
    let load = Command::Deck(DeckId::A, DeckCommand::Load(song));
    remote.send(load).unwrap();
    render(&mut renderer);
    let next = Engine::new(remote.sample_rate());
    remote.send(Command::Become(Box::new(next))).unwrap();
    for _ in 0..4 {
        render(&mut renderer);
    }
    assert!(remote.is_settled());
    assert!(watch.upgrade().is_some());
    assert_eq!(remote.snapshot().decks[0].track, None);
    assert!(watch.upgrade().is_none());
}

#[test]
fn tracks_in_a_score_are_freed_on_the_interface_side() {
    let load = |track| Step::Deck(DeckId::A, DeckCommand::Load(track));
    let wait = || Step::Wait(Moment::Seconds(60.0));
    let forget = |song: Arc<Track>, commands: Vec<Command>| {
        let (mut remote, mut renderer) = link(48_000.0);
        let watch = Arc::downgrade(&song);
        drop(song);
        for command in commands {
            remote.send(command).unwrap();
            render(&mut renderer);
        }
        assert!(watch.upgrade().is_some());
        remote.snapshot();
        assert!(watch.upgrade().is_none());
    };
    let song = track(1);
    let never_loaded = vec![
        Command::Later(wait()),
        Command::Later(load(song.clone())),
        Command::DropScore,
    ];
    forget(song, never_loaded);
    let song = track(1);
    let replaced = vec![
        Command::Later(load(song.clone())),
        Command::Deck(DeckId::A, DeckCommand::Load(track(2))),
    ];
    forget(song, replaced);
    let song = track(1);
    let steps = [wait(), load(song.clone())];
    let next = rehearsed(&steps, 0);
    drop(steps);
    forget(
        song,
        vec![Command::Become(Box::new(next)), Command::DropScore],
    );
}

#[test]
fn a_track_both_engines_have_is_freed_too() {
    let (mut remote, mut renderer) = link(48_000.0);
    let song = track(1);
    let watch = Arc::downgrade(&song);
    let load = |track| DeckCommand::Load(track);
    let steps = [Step::Deck(DeckId::A, load(song.clone()))];
    remote.send(Command::Deck(DeckId::A, load(song))).unwrap();
    let next = rehearsed(&steps, 1);
    drop(steps);
    remote.send(Command::Become(Box::new(next))).unwrap();
    render(&mut renderer);
    remote
        .send(Command::Deck(DeckId::A, load(track(2))))
        .unwrap();
    for _ in 0..4 {
        render(&mut renderer);
    }
    remote.snapshot();
    // Kept while there is a mix, which may go back to it.
    assert!(watch.upgrade().is_some());
    remote.send(Command::DropScore).unwrap();
    render(&mut renderer);
    remote.snapshot();
    assert!(watch.upgrade().is_none());
}

#[test]
fn a_dropped_engine_is_reported_at_once() {
    let (mut remote, _) = link(48_000.0);
    assert_eq!(
        remote.send(Command::Crossfader(0.0, Pace::AT_ONCE)),
        Err(Unresponsive::Disconnected)
    );
    assert!(remote.is_settled());
}

#[test]
fn a_stalled_engine_is_reported() {
    let (mut remote, _renderer) = link(48_000.0);
    let failure =
        (0..10_000).find_map(|_| remote.send(Command::Crossfader(0.0, Pace::AT_ONCE)).err());
    assert_eq!(failure, Some(Unresponsive::Full));
    assert_eq!(remote.check_room(3), Err(Unresponsive::Full));
}

#[test]
fn a_rejected_step_can_be_retried_without_skipping_a_line() {
    let (mut remote, mut renderer) = link(48_000.0);
    while remote.send(Command::Crossfader(0.0, Pace::AT_ONCE)).is_ok() {}
    assert_eq!(
        remote.send(Command::Later(Step::Event)),
        Err(Unresponsive::Full)
    );
    render(&mut renderer);
    assert!(remote.is_settled());
    assert_eq!(remote.snapshot().performed, 0);
    remote.send(Command::Later(Step::Event)).unwrap();
    render(&mut renderer);
    assert_eq!(remote.snapshot().performed, 1);
}
