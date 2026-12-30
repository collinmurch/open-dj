#[path = "../src/reading/shared.rs"]
mod shared;

use engine::{Track, TrackId};
use shared::Shared;
use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

fn overlap(result: anyhow::Result<Track>) -> [anyhow::Result<Arc<Track>>; 2] {
    let reads = Shared::default();
    let id = TrackId(7);
    let cx = || Context::from_waker(Waker::noop());
    let mut second = pin!(reads.track(id, || panic!("decoded twice")));
    let first = reads.track(id, || {
        assert!(second.as_mut().poll(&mut cx()).is_pending());
        result
    });
    let Poll::Ready(first) = Box::pin(first).as_mut().poll(&mut cx()) else {
        panic!("the decoder waited")
    };
    let Poll::Ready(second) = second.poll(&mut cx()) else {
        panic!("the waiter never heard back")
    };
    [first, second]
}

#[test]
fn concurrent_requests_share_one_recording() {
    let track = Track::new(TrackId(7), 48_000.0, vec![[0.25; 2]], None);
    let [first, second] = overlap(Ok(track)).map(Result::unwrap);
    assert!(Arc::ptr_eq(&first, &second));
}

#[test]
fn both_requests_report_the_cause_of_failure() {
    let error = anyhow::anyhow!("bad header").context("reading track");
    for result in overlap(Err(error)) {
        assert_eq!(
            format!("{:#}", result.unwrap_err()),
            "reading track: bad header"
        );
    }
}
