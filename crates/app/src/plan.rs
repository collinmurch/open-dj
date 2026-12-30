use crate::mix::{Act, Line};
use engine::DeckId;
use library::Entry;
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Plan {
    pub(crate) lines: Arc<[Line]>,
    pub(crate) loads: Arc<[Load]>,
}

pub(crate) struct Load {
    /// Its index in the mix's lines.
    pub(crate) line: usize,
    pub(crate) deck: DeckId,
    pub(crate) entry: Entry,
}

impl Plan {
    pub(crate) fn recordings(&self) -> impl Iterator<Item = engine::TrackId> + '_ {
        self.loads.iter().map(|load| load.entry.id)
    }

    pub(crate) fn resolve(
        lines: Arc<[Line]>,
        entries: &[Entry],
        index: &library::Index,
    ) -> anyhow::Result<Self> {
        let indexed = lines.iter().enumerate();
        let loads = indexed.filter_map(|(line, Line { act, .. })| match act {
            Act::Load(deck, title) => Some((line, *deck, title)),
            _ => None,
        });
        let found = loads.map(|(line, deck, title)| {
            let entry = index.titled(entries, title)?.clone();
            anyhow::Ok(Load { line, deck, entry })
        });
        let loads = found.collect::<anyhow::Result<_>>()?;
        Ok(Self { lines, loads })
    }
}
