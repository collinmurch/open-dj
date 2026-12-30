//! Works out the way to a line of a mix, for the engine to continue from.

use crate::{
    DjView,
    mix::{Act, Line},
    plan::{Load, Plan},
};
use anyhow::Context as _;
use engine::{DeckCommand, DeckId, Engine, Step, Timeline, Track, TrackId};
use gpui::{AppContext as _, AsyncApp, Context, Task, WeakEntity};
use library::Entry;
use std::{collections::HashMap, sync::Arc};

/// Steps to send ahead. The engine holds a thousand, and a mix may be longer.
pub(crate) const AHEAD: usize = 256;
/// The least to stop before a line, so that it still happens. Too short to notice.
const JUST_BEFORE_SECONDS: f64 = 0.01;
/// A track needed sooner than this may not be read in time if left until the mix continues.
pub(crate) const SOON_SECONDS: f64 = 2.0;

type Read = fn(&mut DjView, Entry, &mut Context<DjView>) -> Task<anyhow::Result<Arc<Track>>>;

/// Reads only as much music as it takes to reach a place in a mix.
pub(crate) struct Rehearsal {
    plan: Plan,
    end: usize,
    /// The tracks that matter, with sound only where it is heard.
    tracks: HashMap<TrackId, Arc<Track>>,
}

impl Rehearsal {
    pub(crate) fn new(plan: Plan) -> Self {
        Self {
            end: plan.lines.len(),
            plan,
            tracks: HashMap::new(),
        }
    }

    /// An engine about `lead` seconds before the line at `target`. Fastest with the `timeline` of
    /// the whole mix.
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
            None => Arc::new(self.timeline(None, view, cx).await?),
        };
        // A moment is reached once the wait for it is over.
        let waits = self.plan.lines.get(target).is_some_and(Line::waits);
        let way = timeline.way(target + usize::from(waits), lead.max(JUST_BEFORE_SECONDS));
        let way = way.context("The mix never gets to that line")?;
        // The engine gets the rest as usual, once it continues.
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
        previous: Option<(Arc<Timeline>, usize)>,
        view: &WeakEntity<DjView>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<Timeline> {
        self.read(0, DjView::outline, view, cx).await?;
        let steps = self.steps();
        let sample_rate = view.update(cx, |view, _| view.remote.sample_rate())?;
        let timeline = cx.background_spawn(async move {
            match previous {
                Some((timeline, first)) => timeline.revised(sample_rate, &steps, first),
                None => Timeline::new(sample_rate, &steps),
            }
        });
        Ok(timeline.await)
    }

    fn loads(&self) -> impl DoubleEndedIterator<Item = &Load> {
        self.plan.loads.iter().filter(|load| load.line < self.end)
    }

    /// Reads the tracks on the decks after this many lines, and any loaded later.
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
        // An unknown outline needs a full decode. Keep only one in flight per rehearsal.
        for entry in wanted {
            let reading = view.update(cx, |view, cx| read(view, entry, cx))?;
            let track = reading.await?;
            self.tracks.insert(track.id, track);
        }
        Ok(())
    }

    fn steps(&self) -> Vec<Step> {
        let mut loads = self.loads();
        let steps = self.plan.lines[..self.end]
            .iter()
            .filter_map(|line| match &line.act {
                Act::Step(step) => Some(step.clone()),
                Act::Say(_) | Act::Block(..) => Some(Step::Event),
                Act::Load(deck, _) => {
                    let id = loads.next()?.entry.id;
                    // A track replaced before it matters only needs to exist.
                    let gone = || Arc::new(Track::remembered(id, 1.0, 0, None));
                    let track = self.tracks.get(&id).cloned().unwrap_or_else(gone);
                    Some(Step::Deck(*deck, DeckCommand::Load(track)))
                }
            });
        steps.collect()
    }
}
