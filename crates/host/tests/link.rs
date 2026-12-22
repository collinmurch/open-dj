use engine::{Command, DeckCommand, DeckId, Frame, Output, Track, TrackId};
use host::{Renderer, Unresponsive, link};
use std::sync::Arc;

fn track(id: u64) -> Arc<Track> {
    let frames = vec![[0.1; 2]; 48_000].into();
    Arc::new(Track {
        id: TrackId(id),
        sample_rate: 48_000.0,
        frames,
        grid: None,
    })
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
    remote.send(Command::Crossfader(0.2)).unwrap();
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
    remote.send(load(track(3))).unwrap();
    assert!(watch.upgrade().is_none());
}

#[test]
fn a_dropped_engine_is_reported_at_once() {
    let (mut remote, _) = link(48_000.0);
    assert_eq!(remote.send(Command::Crossfader(0.0)), Err(Unresponsive));
    assert!(remote.is_settled());
}

#[test]
fn a_stalled_engine_is_reported() {
    let (mut remote, _renderer) = link(48_000.0);
    let failure = (0..10_000).find_map(|_| remote.send(Command::Crossfader(0.0)).err());
    assert_eq!(failure, Some(Unresponsive));
}
