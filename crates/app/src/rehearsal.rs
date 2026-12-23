//! Finds the way to a line of a mix, which the engine can then go on from.

use crate::{
    DjView,
    mix::{Act, Line},
};
use analysis::Analyzed;
use anyhow::Context as _;
use engine::{DeckCommand, DeckId, Engine, Step, Track, TrackId};
use gpui::{AppContext as _, AsyncApp, WeakEntity};
use library::Entry;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// How long before a line to go on from, so that it can be seen to happen.
const LEAD_SECONDS: f64 = 5.0;
/// How many tracks to read at the same time. Each takes a lot of memory.
const TRACKS_AT_ONCE: usize = 4;

pub(crate) struct Rehearsal {
    /// As far as the engine is to be given them.
    pub(crate) lines: Vec<Line>,
    /// The track for each line that loads one, and perhaps more.
    pub(crate) entries: Vec<Entry>,
    pub(crate) whole: HashMap<TrackId, Analyzed>,
    /// Enough of the tracks that are over by then.
    pub(crate) outlines: HashMap<TrackId, Arc<Track>>,
}

impl Rehearsal {
    /// An engine that is about to perform the line at `target`.
    pub(crate) async fn go_to(
        &mut self,
        target: usize,
        sample_rate: f64,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<Engine> {
        let mut performed = target;
        loop {
            self.read(&self.heard_after(performed), view, cx).await?;
            let steps = self.steps()?;
            let engine = cx.background_spawn(async move {
                Engine::rehearse(sample_rate, &steps, target, LEAD_SECONDS)
            });
            let engine = engine.await.context("The mix never gets to that line")?;
            // That little before, another track may still have been on a deck.
            performed = engine.snapshot().performed as usize;
            let mut heard = self.heard_after(performed).into_iter();
            if heard.all(|track| self.whole.contains_key(&track)) {
                return Ok(engine);
            }
        }
    }

    /// How many seconds in each line is performed.
    pub(crate) async fn times(
        &mut self,
        sample_rate: f64,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<Vec<f64>> {
        self.read(&HashSet::new(), view, cx).await?;
        let steps = self.steps()?;
        let times = cx.background_spawn(async move { Engine::times(sample_rate, &steps) });
        Ok(times.await)
    }

    /// Each line that loads a track, onto which deck, and which track.
    pub(crate) fn loads(&self) -> impl Iterator<Item = (usize, DeckId, &Entry)> {
        let lines = self.lines.iter().enumerate();
        let loads = lines.filter_map(|(index, line)| match line.act {
            Act::Load(deck, _) => Some((index, deck)),
            Act::Step(_) => None,
        });
        loads
            .zip(&self.entries)
            .map(|((index, deck), entry)| (index, deck, entry))
    }

    /// The tracks on the decks once so many lines have been performed, and any loaded later.
    fn heard_after(&self, performed: usize) -> HashSet<TrackId> {
        let (before, after) = self
            .loads()
            .partition::<Vec<_>, _>(|(index, ..)| *index < performed);
        let on_decks = DeckId::ALL.into_iter().filter_map(|id| {
            let mut loads = before.iter().rev();
            loads.find(|(_, deck, _)| *deck == id)
        });
        on_decks.chain(&after).map(|(.., entry)| entry.id).collect()
    }

    /// Reads the tracks nothing is known about, and those `heard` that are not at hand.
    async fn read(
        &mut self,
        heard: &HashSet<TrackId>,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<()> {
        let missing = self.loads().filter(|(.., entry)| {
            let is_enough = !heard.contains(&entry.id) && self.outlines.contains_key(&entry.id);
            !is_enough && !self.whole.contains_key(&entry.id)
        });
        let missing = missing.map(|(.., entry)| (entry.id, entry.clone()));
        let missing = missing.collect::<HashMap<_, _>>().into_values();
        for few in missing.collect::<Vec<_>>().chunks(TRACKS_AT_ONCE) {
            let reading = view.update(cx, |view, cx| {
                let reading = few.iter().map(|entry| view.read_track(entry.clone(), cx));
                reading.collect::<Vec<_>>()
            })?;
            for reading in reading {
                let (read, track, summary) = reading.await?;
                view.update(cx, |view, cx| view.show_summary(track, summary, cx))?;
                self.outlines.insert(track, Arc::new(read.track.outline()));
                if heard.contains(&track) {
                    self.whole.insert(track, read);
                }
            }
        }
        Ok(())
    }

    fn steps(&self) -> anyhow::Result<Vec<Step>> {
        let mut entries = self.entries.iter();
        let steps = self.lines.iter().map(|line| match &line.act {
            Act::Step(step) => Some(step.clone()),
            Act::Load(deck, _) => {
                let id = entries.next()?.id;
                let whole = self.whole.get(&id).map(|read| &read.track);
                let track = whole.or_else(|| self.outlines.get(&id))?;
                Some(Step::Deck(*deck, DeckCommand::Load(track.clone())))
            }
        });
        let steps = steps.collect::<Option<_>>();
        steps.context("a track in the mix was not read")
    }
}
