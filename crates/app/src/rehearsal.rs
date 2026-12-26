//! Finds the way to a line of a mix, which the engine can then go on from.

use crate::{
    DjView,
    language::{Act, Line},
    reading::READERS,
};
use anyhow::Context as _;
use engine::{DeckCommand, DeckId, Engine, Step, Track, TrackId};
use gpui::{AppContext as _, AsyncApp, WeakEntity};
use library::Entry;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// The least to stop before a line, so that it is still to happen. It is too little to notice.
const JUST_BEFORE_SECONDS: f64 = 0.01;

/// A line of a mix that loads a track.
#[derive(Clone, Debug)]
pub(crate) struct Load {
    /// Which of the mix's lines it is.
    pub(crate) line: usize,
    deck: DeckId,
    pub(crate) entry: Entry,
}

impl Load {
    pub(crate) fn find_all(lines: &[Line], entries: &[Entry]) -> anyhow::Result<Arc<[Self]>> {
        let lines = lines.iter().enumerate();
        let loads = lines.filter_map(|(line, Line { act, .. })| match act {
            Act::Load(deck, title) => Some((line, *deck, title)),
            Act::Step(_) => None,
        });
        let found = loads.map(|(line, deck, title)| {
            let entry = library::titled(entries, title)?.clone();
            Ok(Self { line, deck, entry })
        });
        found.collect()
    }
}

pub(crate) struct Rehearsal {
    lines: Arc<[Line]>,
    loads: Arc<[Load]>,
    /// How many of `lines` to give the engine.
    pub(crate) end: usize,
    /// With their sound only where that is heard.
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

    /// An engine that is about `lead` seconds from performing the line at `target`.
    pub(crate) async fn go_to(
        &mut self,
        target: usize,
        lead: f64,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<Engine> {
        // A moment has come once the wait for it is over.
        let waits = self.lines.get(target).is_some_and(Line::waits);
        let count = target + usize::from(waits);
        let lead = lead.max(JUST_BEFORE_SECONDS);
        let mut performed = target;
        loop {
            self.read(&self.heard_after(performed), view, cx).await?;
            let steps = self.steps()?;
            let sample_rate = view.update(cx, |view, _| view.remote.sample_rate())?;
            let engine =
                cx.background_spawn(
                    async move { Engine::rehearse(sample_rate, &steps, count, lead) },
                );
            let engine = engine.await.context("The mix never gets to that line")?;
            // That little before, another track may still have been on a deck.
            performed = engine.snapshot().performed as usize;
            if self.missing(&self.heard_after(performed)).is_empty() {
                return Ok(engine);
            }
        }
    }

    /// How many seconds in each line is performed.
    pub(crate) async fn times(
        &mut self,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<Vec<f64>> {
        self.read(&HashSet::new(), view, cx).await?;
        let steps = self.steps()?;
        let sample_rate = view.update(cx, |view, _| view.remote.sample_rate())?;
        let times = cx.background_spawn(async move { Engine::times(sample_rate, &steps) });
        Ok(times.await)
    }

    fn loads(&self) -> impl DoubleEndedIterator<Item = &Load> {
        self.loads.iter().filter(|load| load.line < self.end)
    }

    /// The tracks on the decks once so many lines have been performed, and any loaded later.
    fn heard_after(&self, performed: usize) -> HashSet<TrackId> {
        let on_decks = DeckId::ALL.into_iter().filter_map(|deck| {
            let mut before = self.loads().rev().filter(|load| load.line < performed);
            before.find(|load| load.deck == deck)
        });
        let later = self.loads().filter(|load| load.line >= performed);
        on_decks.chain(later).map(|load| load.entry.id).collect()
    }

    /// The tracks nothing is known about, and those `heard` that are known only in outline.
    fn missing(&self, heard: &HashSet<TrackId>) -> Vec<Entry> {
        let is_missing = |id: &TrackId| match self.tracks.get(id) {
            Some(track) => heard.contains(id) && track.is_outline(),
            None => true,
        };
        let entries = self.loads().map(|load| (load.entry.id, &load.entry));
        let missing = entries.filter(|(id, _)| is_missing(id));
        let missing = missing.collect::<HashMap<_, _>>();
        missing.into_values().cloned().collect()
    }

    async fn read(
        &mut self,
        heard: &HashSet<TrackId>,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<()> {
        for few in self.missing(heard).chunks(READERS) {
            let reading = view.update(cx, |view, cx| {
                let reading = few
                    .iter()
                    .cloned()
                    .map(|entry| match heard.contains(&entry.id) {
                        true => view.track(entry, cx),
                        false => view.outline(entry, cx),
                    });
                reading.collect::<Vec<_>>()
            })?;
            for reading in reading {
                let track = reading.await?;
                self.tracks.insert(track.id, track);
            }
        }
        Ok(())
    }

    fn steps(&self) -> anyhow::Result<Vec<Step>> {
        let mut loads = self.loads();
        let steps = self.lines[..self.end].iter().map(|line| match &line.act {
            Act::Step(step) => Some(step.clone()),
            Act::Load(deck, _) => {
                let track = self.tracks.get(&loads.next()?.entry.id)?;
                Some(Step::Deck(*deck, DeckCommand::Load(track.clone())))
            }
        });
        let steps = steps.collect::<Option<_>>();
        steps.context("a track in the mix was not read")
    }
}
