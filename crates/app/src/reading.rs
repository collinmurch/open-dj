//! Finds tracks, and reads them.

mod reads;
mod shared;

use crate::{
    DjView, Line, list::List, plan::Plan, settings_store::SettingsStore, tabs::Tab, waveform::Drawn,
};
use analysis::Waveform;
use anyhow::Context as _;
use desktop::Desktop;
use engine::{Command, DeckCommand, DeckId, Track, TrackId};
use gpui::{Context, PathPromptOptions, SharedString, Task, prelude::*};
use library::{Entry, Library, Summary};
use settings::Settings;
use std::{
    collections::HashMap,
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

pub(crate) struct Music {
    /// Used only on background threads.
    reads: Arc<reads::Reads>,
    /// Where `~` is.
    home: PathBuf,
    /// The folder that `list` came from, before files were added.
    folder: Option<PathBuf>,
    pub(crate) list: List<Entry>,
    index: library::Index,
    unread: usize,
    drawn: HashMap<TrackId, Drawn>,
    loading: [Option<Task<()>>; 2],
    /// Replacing this cancels the library's remaining work.
    job: Task<()>,
    adding: Task<()>,
    /// A folder is being scanned, so `list` is out of date.
    is_scanning: bool,
}

impl Music {
    pub(crate) fn new(library: Library, home: PathBuf) -> Self {
        Self {
            reads: Arc::new(reads::Reads::new(library)),
            home,
            folder: None,
            list: List::new(),
            index: library::Index::default(),
            unread: 0,
            drawn: HashMap::new(),
            loading: [None, None],
            job: Task::ready(()),
            adding: Task::ready(()),
            is_scanning: false,
        }
    }

    pub(crate) fn replace(&mut self, catalog: Catalog) {
        self.index = catalog.index;
        self.list.replace(catalog.entries);
    }

    pub(crate) fn plan(&self, lines: Arc<[Line]>) -> anyhow::Result<Plan> {
        Plan::resolve(lines, &self.list.items, &self.index)
    }

    pub(crate) fn unread(&self) -> usize {
        self.unread
    }

    pub(crate) fn is_scanning(&self) -> bool {
        self.is_scanning
    }

    /// Cancels whatever is loading on the decks.
    pub(crate) fn stop_loading(&mut self) {
        self.loading = [None, None];
    }

    pub(crate) fn folder_name(&self) -> SharedString {
        let Some(folder) = &self.folder else {
            return "".into();
        };
        match folder.strip_prefix(&self.home) {
            Ok(inside) => Path::new("~").join(inside).display().to_string().into(),
            Err(_) => folder.display().to_string().into(),
        }
    }
}

impl DjView {
    pub(crate) fn choose(
        &mut self,
        is_folder: bool,
        prompt: &'static str,
        open: fn(&mut Self, PathBuf, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: !is_folder,
            directories: is_folder,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(mut paths))) = chosen.await
                && let Some(path) = paths.pop()
            {
                view.update(cx, |view, cx| open(view, path, cx)).ok();
            }
        })
        .detach();
    }

    pub(crate) fn choose_folder(&mut self, cx: &mut Context<Self>) {
        self.choose(true, "Open", Self::open_folder, cx);
    }

    pub(crate) fn choose_mix(&mut self, cx: &mut Context<Self>) {
        self.choose(false, "Load", Self::load_mix, cx);
    }

    /// Applies changed settings. While they cannot be read, nothing changes.
    pub(crate) fn follow_settings(&mut self, cx: &mut Context<Self>) {
        let settings = match SettingsStore::get(cx) {
            Ok(settings) => settings.clone(),
            Err(problem) => return self.report(problem, cx),
        };
        let before = self.settings.replace(settings.clone());
        let changed = |folder: fn(&Settings) -> &Path| {
            let now = folder(&settings);
            (before.as_ref().map(folder) != Some(now)).then(|| now.to_owned())
        };
        self.status.clear();
        if let Some(music) = changed(|settings| &settings.library.folder) {
            self.open_folder(music, cx);
        }
        if changed(Settings::mixes_folder).is_some() {
            self.find_mixes(cx);
        }
        cx.notify();
    }

    pub(crate) fn edit(&self, file: PathBuf, cx: &mut Context<Self>) {
        self.ask_desktop(move |desktop| desktop.edit(&file), cx);
    }

    pub(crate) fn reveal(&self, file: PathBuf, cx: &mut Context<Self>) {
        self.ask_desktop(move |desktop| desktop.reveal(&file), cx);
    }

    fn ask_desktop(
        &self,
        ask: impl FnOnce(&dyn Desktop) -> anyhow::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let desktop = self.system.desktop.clone();
        let asked = cx.background_spawn(async move { ask(&*desktop) });
        cx.spawn(async move |view, cx| {
            if let Err(error) = asked.await {
                view.update(cx, |view, cx| view.report(error, cx)).ok();
            }
        })
        .detach();
    }

    pub(crate) fn edit_settings(&mut self, cx: &mut Context<Self>) {
        match SettingsStore::file(cx) {
            Ok(file) => self.edit(file, cx),
            Err(error) => self.report(error, cx),
        }
    }

    /// Shows what is in `folder` at once, then reads whatever is new.
    pub fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.status.clear();
        self.music.unread = 0;
        self.music.is_scanning = true;
        self.music.adding = Task::ready(());
        let reads = self.music.reads.clone();
        let find = cx.background_spawn({
            let folder = folder.clone();
            async move { library::find(&folder) }
        });
        self.music.job = cx.spawn(async move |view, cx| {
            let found = find.await;
            // Separate from the search, since opening another folder meanwhile cancels this.
            let entries = cx.background_spawn(async move {
                let mut library = lock(&reads.library);
                library.replace(&found?)?;
                let entries = library.entries()?;
                drop(library);
                anyhow::Ok(Catalog::new(entries))
            });
            let entries = entries.await;
            view.update(cx, |view, cx| {
                view.music.is_scanning = false;
                match entries {
                    Ok(entries) => {
                        view.music.folder = Some(folder);
                        view.show_entries(entries, cx);
                    }
                    Err(error) => view.report(error, cx),
                }
                view.advance_performance(cx);
            })
            .ok();
        });
    }

    /// Opens a folder or a mix. Adds music to the library, and loads it on the deck it was dropped
    /// on.
    pub fn open_paths(&mut self, paths: &[PathBuf], deck: Option<DeckId>, cx: &mut Context<Self>) {
        if let Some(mix) = paths.iter().find(|path| library::is_mix(path)) {
            return self.load_mix(mix.clone(), cx);
        }
        let (reads, paths) = (self.music.reads.clone(), paths.to_vec());
        // A scan replaces the whole list, so wait for it.
        let scan = match self.music.is_scanning {
            true => mem::replace(&mut self.music.job, Task::ready(())),
            false => Task::ready(()),
        };
        self.music.adding = cx.spawn(async move |view, cx| {
            scan.await;
            let added = cx.background_spawn(async move { add(&reads.library, &paths) });
            let added = added.await;
            view.update(cx, |view, cx| match added {
                Ok(Added::Folder(folder)) => view.open_folder(folder, cx),
                Ok(Added::Tracks { entries, first }) => {
                    view.show_entries(entries, cx);
                    if view.tab() == Tab::Mixes {
                        view.choose_tab(Tab::Music, cx);
                    }
                    view.music.list.go_to(first);
                    if let Some(deck) = deck {
                        view.load_selected(deck, cx);
                    }
                }
                Err(error) => view.report(error, cx),
            })
            .ok();
        });
    }

    fn show_entries(&mut self, catalog: Catalog, cx: &mut Context<Self>) {
        let unread: Vec<_> = catalog
            .entries
            .iter()
            .filter(|entry| entry.summary.is_none())
            .cloned()
            .collect();
        self.music.unread = unread.len();
        self.music.replace(catalog);

        let reads = self.music.reads.clone();
        // One at a time, since each is decoded in memory.
        self.music.job = cx.spawn(async move |view, cx| {
            for entry in unread {
                let reads = reads.clone();
                let id = entry.id;
                let read = cx.background_spawn(async move {
                    let track = reads.outline(&entry).await?;
                    anyhow::Ok(Summary::of(&track))
                });
                let read = read.await;
                let shown = view.update(cx, |view, cx| {
                    view.music.unread -= 1;
                    match read {
                        Ok(summary) => view.show_summary(id, summary, cx),
                        Err(error) => view.report(error, cx),
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
        });
        cx.notify();
    }

    fn show_summary(&mut self, track: TrackId, summary: Summary, cx: &mut Context<Self>) {
        if let Some(row) = self.music.index.row(track) {
            self.music.list.items[row].summary = Some(summary);
        }
        cx.notify();
    }

    pub(crate) fn load(&mut self, id: DeckId, entry: Entry, cx: &mut Context<Self>) {
        self.status.clear();
        let read = self.track(entry, cx);
        self.music.loading[id as usize] = Some(cx.spawn(async move |view, cx| {
            let read = read.await;
            view.update(cx, |view, cx| {
                view.music.loading[id as usize] = None;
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
        // The selected track only counts while it is in sight.
        if self.tab() != Tab::Mixes
            && let Some(entry) = self.selected().cloned()
        {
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
        self.music.loading[id as usize].is_some()
    }

    /// Reads a track, unless the engine still has it, and prepares its waveform.
    pub(crate) fn track(
        &self,
        entry: Entry,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<Arc<Track>>> {
        if let Some(track) = self.remote.track(entry.id) {
            return Task::ready(Ok(track));
        }
        let reads = self.music.reads.clone();
        let read = cx.background_spawn(async move { reads.track(&entry).await });
        cx.spawn(async move |view, cx| {
            let track = read.await?;
            view.update(cx, |view, cx| {
                view.show_summary(track.id, Summary::of(&track), cx);
                view.prepare_waveform(track.clone(), cx);
            })?;
            Ok(track)
        })
    }

    /// The track can play while this runs.
    fn prepare_waveform(&self, track: Arc<Track>, cx: &mut Context<Self>) {
        if self.music.drawn.contains_key(&track.id) {
            return;
        }
        let drawn = cx.background_spawn(async move {
            let waveform = Arc::new(Waveform::new(&track));
            let track = Arc::new(track.outline());
            Drawn { track, waveform }
        });
        cx.spawn(async move |view, cx| {
            let drawn = drawn.await;
            view.update(cx, |view, cx| {
                view.music.drawn.insert(drawn.track.id, drawn);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A track without its sound, from what is already known if possible.
    pub(crate) fn outline(
        &self,
        entry: Entry,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<Arc<Track>>> {
        let reads = self.music.reads.clone();
        cx.background_spawn(async move { reads.outline(&entry).await.map(Arc::new) })
    }

    /// The waveform of a deck's track.
    pub(crate) fn drawn(&self, id: DeckId) -> Option<Drawn> {
        let track = self.snapshot.deck(id).track?;
        self.music.drawn.get(&track).cloned()
    }

    pub(crate) fn title_of(&self, track: TrackId) -> SharedString {
        let entry = self
            .music
            .index
            .row(track)
            .map(|row| &self.music.list.items[row]);
        entry.map_or_else(SharedString::default, |entry| entry.title.clone().into())
    }
}

pub(crate) struct Catalog {
    entries: Vec<Entry>,
    index: library::Index,
}

impl Catalog {
    pub(crate) fn new(entries: Vec<Entry>) -> Self {
        Self {
            index: library::Index::new(&entries),
            entries,
        }
    }
}

enum Added {
    /// To be opened instead of the current folder.
    Folder(PathBuf),
    Tracks {
        entries: Catalog,
        first: usize,
    },
}

fn add(library: &Mutex<Library>, paths: &[PathBuf]) -> anyhow::Result<Added> {
    if let [folder] = paths
        && folder.is_dir()
    {
        return Ok(Added::Folder(folder.clone()));
    }
    let mut files = Vec::new();
    for path in paths {
        files.extend(library::find(path)?);
    }
    let first = files
        .first()
        .context("This is not music that can be played")?;
    let mut library = lock(library);
    library.add(&files)?;
    let entries = library.entries()?;
    drop(library);
    let first = entries.iter().position(|entry| entry.path == first.path());
    Ok(Added::Tracks {
        entries: Catalog::new(entries),
        first: first.context("It is not in the library")?,
    })
}

fn lock(library: &Mutex<Library>) -> MutexGuard<'_, Library> {
    library.lock().unwrap_or_else(PoisonError::into_inner)
}
