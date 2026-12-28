//! Finds the way to a line of a mix, which the engine can then go on from.

use crate::{
    DjView,
    mix::{Act, Line},
};
use anyhow::Context as _;
use engine::{DeckCommand, DeckId, Engine, Step, Timeline, Track, TrackId};
use gpui::{AppContext as _, AsyncApp, Context, Task, WeakEntity};
use library::Entry;
use std::{collections::HashMap, sync::Arc};

/// The engine holds a thousand steps, and a mix may be longer.
pub(crate) const AHEAD: usize = 256;
/// The least to stop before a line, so that it is still to happen. It is too little to notice.
const JUST_BEFORE_SECONDS: f64 = 0.01;
/// A track to be loaded sooner than this may not be read in time if the mix goes on without it.
pub(crate) const SOON_SECONDS: f64 = 2.0;

/// A line of a mix that loads a track.
#[derive(Clone, Debug)]
pub(crate) struct Load {
    /// Which of the mix's lines it is.
    pub(crate) line: usize,
    pub(crate) deck: DeckId,
    pub(crate) entry: Entry,
}

impl Load {
    pub(crate) fn find_all(lines: &[Line], entries: &[Entry]) -> anyhow::Result<Arc<[Self]>> {
        let lines = lines.iter().enumerate();
        let loads = lines.filter_map(|(line, Line { act, .. })| match act {
            Act::Load(deck, title) => Some((line, *deck, title)),
            _ => None,
        });
        let found = loads.map(|(line, deck, title)| {
            let entry = library::titled(entries, title)?.clone();
            Ok(Self { line, deck, entry })
        });
        found.collect()
    }
}

type Read = fn(&DjView, Entry, &mut Context<DjView>) -> Task<anyhow::Result<Arc<Track>>>;

/// Reads as much of the music in a mix as it takes to get somewhere in it.
pub(crate) struct Rehearsal {
    lines: Arc<[Line]>,
    loads: Arc<[Load]>,
    /// How many of `lines` to give the engine.
    end: usize,
    /// Those that matter, with their sound only where that is heard.
    tracks: HashMap<TrackId, Arc<Track>>,
}

impl Rehearsal {
    pub(crate) fn new(lines: Arc<[Line]>, loads: Arc<[Load]>) -> Self {
        Self {
            end: lines.len(),
            lines,
            loads,
            tracks: HashMap::new(),
        }
    }

    /// An engine that is about `lead` seconds from performing the line at `target`. Quickest with the
    /// `timeline` of the whole mix.
    pub(crate) async fn go_to(
        mut self,
        target: usize,
        lead: f64,
        timeline: Option<Arc<Timeline>>,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<Engine> {
        let after_next = self.loads().filter(|load| load.line > target).nth(1);
        let end = after_next.map_or(self.end, |load| load.line);
        self.end = end.min(target + AHEAD);
        let timeline = match timeline {
            Some(timeline) => timeline,
            None => Arc::new(self.timeline(view, cx).await?),
        };
        // A moment has come once the wait for it is over.
        let waits = self.lines.get(target).is_some_and(Line::waits);
        let way = timeline.way(target + usize::from(waits), lead.max(JUST_BEFORE_SECONDS));
        let way = way.context("The mix never gets to that line")?;
        // The engine is sent the rest as usual, once it goes on from there.
        let is_later = |load: &&Load| {
            let soon = way.seconds + SOON_SECONDS;
            load.line >= way.performed && timeline.time(load.line).is_none_or(|time| time > soon)
        };
        let end = self.loads().find(is_later).map(|load| load.line);
        self.end = end.unwrap_or(self.end);

        self.read(way.from, DjView::outline, view, cx).await?;
        self.read(way.performed, DjView::track, view, cx).await?;
        let steps = self.steps();
        let engine = cx.background_spawn(async move { timeline.go(&way, &steps) });
        Ok(engine.await)
    }

    pub(crate) async fn timeline(
        &mut self,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<Timeline> {
        self.read(0, DjView::outline, view, cx).await?;
        let steps = self.steps();
        let sample_rate = view.update(cx, |view, _| view.remote.sample_rate())?;
        let timeline = cx.background_spawn(async move { Timeline::new(sample_rate, &steps) });
        Ok(timeline.await)
    }

    fn loads(&self) -> impl DoubleEndedIterator<Item = &Load> {
        self.loads.iter().filter(|load| load.line < self.end)
    }

    /// Reads the tracks on the decks once so many lines have been performed, and any loaded later.
    async fn read(
        &mut self,
        performed: usize,
        read: Read,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<()> {
        let on_decks = DeckId::ALL.into_iter().filter_map(|deck| {
            let mut before = self.loads().rev().filter(|load| load.line < performed);
            before.find(|load| load.deck == deck)
        });
        let later = self.loads().filter(|load| load.line >= performed);
        let wanted = on_decks.chain(later);
        let wanted = wanted.map(|load| (load.entry.id, load.entry.clone()));
        let wanted = wanted.collect::<HashMap<_, _>>().into_values();
        let reading = view.update(cx, |view, cx| {
            wanted
                .map(|entry| read(view, entry, cx))
                .collect::<Vec<_>>()
        })?;
        for reading in reading {
            let track = reading.await?;
            self.tracks.insert(track.id, track);
        }
        Ok(())
    }

    fn steps(&self) -> Vec<Step> {
        let mut loads = self.loads();
        let steps = self.lines[..self.end]
            .iter()
            .filter_map(|line| match &line.act {
                Act::Step(step) => Some(step.clone()),
                Act::Say(_) | Act::Block(..) => Some(Step::Event),
                Act::Load(deck, _) => {
                    let id = loads.next()?.entry.id;
                    // One that is off the decks again before it matters only has to be there.
                    let gone = || Arc::new(Track::remembered(id, 1.0, 0, None));
                    let track = self.tracks.get(&id).cloned().unwrap_or_else(gone);
                    Some(Step::Deck(*deck, DeckCommand::Load(track)))
                }
            });
        steps.collect()
    }
}
