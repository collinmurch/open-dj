//! What is learned from files: which tracks there are, and what is in them.

use crate::DjView;
use analysis::Analyzed;
use engine::{Command, DeckCommand, DeckId, Track, TrackId};
use gpui::{Context, PathPromptOptions, SharedString, Task, prelude::*};
use library::{Entry, Library, Summary};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// How many tracks are read at once. Each is held in memory, decoded, while it is.
pub(crate) const READERS: usize = 3;

impl DjView {
    pub(crate) fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(mut folders))) = chosen.await
                && let Some(folder) = folders.pop()
            {
                view.update(cx, |view, cx| view.open_folder(folder, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Shows what is in `folder` at once, then reads whatever is new.
    pub fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.status = None;
        self.unread = 0;
        self.is_scanning = true;
        let library = self.library.clone();
        let scan = cx.background_spawn(async move {
            let files = library::find(&folder)?;
            let mut library = lock(&library);
            library.replace(&files)?;
            library.entries()
        });
        self.library_jobs = vec![cx.spawn(async move |view, cx| {
            let entries = scan.await;
            view.update(cx, |view, cx| {
                view.is_scanning = false;
                match entries {
                    Ok(entries) => view.show_entries(entries, cx),
                    Err(error) => view.report(error, cx),
                }
                view.advance_performance(cx);
            })
            .ok();
        })];
    }

    fn show_entries(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        let mut unread = entries.clone();
        unread.retain(|entry| entry.summary.is_none());
        self.unread = unread.len();
        self.entries = entries;
        self.selected = self.selected.min(self.entries.len().saturating_sub(1));

        let queue = Rc::new(RefCell::new(unread.into_iter()));
        let reader = |_| {
            let (queue, library) = (queue.clone(), self.library.clone());
            cx.spawn(async move |view, cx| {
                while let Some(entry) = { queue.borrow_mut().next() } {
                    let library = library.clone();
                    let read = cx.background_spawn(async move {
                        let read = read(&library, &entry)?;
                        anyhow::Ok((entry.id, Summary::of(&read.track)))
                    });
                    let read = read.await;
                    let shown = view.update(cx, |view, cx| {
                        view.unread -= 1;
                        match read {
                            Ok((track, summary)) => view.show_summary(track, summary, cx),
                            Err(error) => view.report(error, cx),
                        }
                    });
                    if shown.is_err() {
                        return;
                    }
                }
            })
        };
        // The scan that led here is the first of these jobs, and is still running.
        self.library_jobs.extend((0..READERS).map(reader));
        cx.notify();
    }

    fn show_summary(&mut self, track: TrackId, summary: Summary, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == track) {
            entry.summary = Some(summary);
        }
        cx.notify();
    }

    pub(crate) fn load(&mut self, id: DeckId, entry: Entry, cx: &mut Context<Self>) {
        self.status = None;
        let read = self.track(entry, cx);
        self.loading[id as usize] = Some(cx.spawn(async move |view, cx| {
            let read = read.await;
            view.update(cx, |view, cx| {
                view.loading[id as usize] = None;
                match read {
                    Ok(track) => view.send(Command::Deck(id, DeckCommand::Load(track)), cx),
                    Err(error) => view.report(error, cx),
                }
            })
            .ok();
        }));
        cx.notify();
    }

    pub(crate) fn load_selected(&mut self, id: DeckId, cx: &mut Context<Self>) {
        if let Some(entry) = self.selected().cloned() {
            self.load(id, entry, cx);
        }
    }

    pub(crate) fn load_on_free_deck(&mut self, cx: &mut Context<Self>) {
        let free = |id: &DeckId| !self.snapshot.deck(*id).playing && !self.is_loading_deck(*id);
        let empty = |id: &DeckId| free(id) && self.snapshot.deck(*id).track.is_none();
        let decks = DeckId::ALL;
        match decks
            .into_iter()
            .find(empty)
            .or(decks.into_iter().find(free))
        {
            Some(id) => self.load_selected(id, cx),
            None => self.report(anyhow::anyhow!("Both decks are playing"), cx),
        }
    }

    pub(crate) fn is_loading_deck(&self, id: DeckId) -> bool {
        self.loading[id as usize].is_some()
    }

    /// Reads a track, unless the engine still has it, and learns how to draw it.
    pub(crate) fn track(
        &self,
        entry: Entry,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<Arc<Track>>> {
        if let Some(track) = self.remote.track(entry.id) {
            return Task::ready(Ok(track));
        }
        let library = self.library.clone();
        let read = cx.background_spawn(async move { read(&library, &entry) });
        cx.spawn(async move |view, cx| {
            let Analyzed { track, waveform } = read.await?;
            view.update(cx, |view, cx| {
                view.show_summary(track.id, Summary::of(&track), cx);
                let outline = Arc::new(track.outline());
                let drawn = Analyzed {
                    track: outline,
                    waveform,
                };
                view.drawn.insert(track.id, drawn);
            })?;
            Ok(track)
        })
    }

    /// A track without its sound, which need not be read again to know the rest.
    pub(crate) fn outline(
        &self,
        entry: Entry,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<Arc<Track>>> {
        let library = self.library.clone();
        cx.background_spawn(async move {
            let known = lock(&library).outline(entry.id)?;
            let outline = match known {
                Some(outline) => outline,
                None => read(&library, &entry)?.track.outline(),
            };
            Ok(Arc::new(outline))
        })
    }

    /// How to draw the track on a deck.
    pub(crate) fn drawn(&self, id: DeckId) -> Option<Analyzed> {
        let track = self.snapshot.deck(id).track?;
        self.drawn.get(&track).cloned()
    }

    pub(crate) fn title_of(&self, track: TrackId) -> SharedString {
        let entry = self.entries.iter().find(|entry| entry.id == track);
        entry.map_or_else(SharedString::default, |entry| entry.title.clone().into())
    }
}

/// Reads a file, and remembers for next time what that teaches.
fn read(library: &Mutex<Library>, entry: &Entry) -> anyhow::Result<Analyzed> {
    let read = analysis::analyze(entry.id, &entry.path)?;
    lock(library).record(&read.track)?;
    Ok(read)
}

fn lock(library: &Mutex<Library>) -> MutexGuard<'_, Library> {
    library.lock().unwrap_or_else(PoisonError::into_inner)
}
