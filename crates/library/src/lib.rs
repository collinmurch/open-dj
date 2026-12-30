//! The track collection, and what is known about each track.

use analysis::EXTENSIONS;
use anyhow::{Context as _, bail};
use engine::{BeatGrid, Track, TrackId};
use rusqlite::{Connection, OptionalExtension as _, params};
use std::{
    collections::HashMap,
    fs::{self, Metadata},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    iter,
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: TrackId,
    pub path: PathBuf,
    pub title: String,
    pub summary: Option<Summary>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    pub seconds: f64,
    pub bpm: Option<f64>,
}

impl Summary {
    pub fn of(track: &Track) -> Self {
        let beats = track.grid.as_ref();
        Self {
            seconds: track.len() / track.sample_rate,
            bpm: beats.map(|beats| beats.bpm(track.sample_rate)),
        }
    }
}

#[derive(Debug)]
pub struct Library(Connection);

impl Library {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let connection = Connection::open(path)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS track (
                id INTEGER PRIMARY KEY,
                path TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                modified INTEGER NOT NULL,
                seconds REAL,
                bpm REAL
            ) STRICT;
            CREATE TABLE IF NOT EXISTS outline (
                track INTEGER PRIMARY KEY REFERENCES track ON DELETE CASCADE,
                sample_rate REAL NOT NULL,
                length INTEGER NOT NULL,
                beats BLOB NOT NULL
            ) STRICT",
        )?;
        Ok(Self(connection))
    }

    /// Sets the library to exactly `files`. Unchanged ones keep their analysis, and changed ones
    /// are new tracks.
    pub fn replace(&mut self, files: &[File]) -> anyhow::Result<()> {
        self.take_in(
            files,
            "DELETE FROM track WHERE (path, modified) NOT IN (SELECT path, modified FROM seen)",
        )
    }

    pub fn add(&mut self, files: &[File]) -> anyhow::Result<()> {
        self.take_in(
            files,
            "DELETE FROM track WHERE path IN (SELECT path FROM seen)
             AND (path, modified) NOT IN (SELECT path, modified FROM seen)",
        )
    }

    /// Runs `remove`, which can compare against the new files in `seen`, then adds `files`.
    fn take_in(&mut self, files: &[File], remove: &str) -> anyhow::Result<()> {
        let transaction = self.0.transaction()?;
        transaction.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS seen (id INTEGER, path TEXT, title TEXT, modified INTEGER);
             DELETE FROM seen",
        )?;
        for file in files {
            let File { path, modified } = file;
            let title = path.file_stem().unwrap_or_default().to_string_lossy();
            let path = path.to_str().context("file name is not UTF-8")?;
            transaction.execute(
                "INSERT INTO seen VALUES (?1, ?2, ?3, ?4)",
                params![file.id(), path, title, modified],
            )?;
        }
        transaction.execute(remove, [])?;
        transaction.execute(
            "INSERT OR IGNORE INTO track (id, path, title, modified) SELECT * FROM seen",
            [],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn entries(&self) -> anyhow::Result<Vec<Entry>> {
        let mut query = self
            .0
            .prepare("SELECT id, path, title, seconds, bpm FROM track ORDER BY title, path")?;
        let entries = query.query_map([], |row| {
            let seconds: Option<f64> = row.get(3)?;
            let bpm = row.get(4)?;
            Ok(Entry {
                id: TrackId(row.get::<_, i64>(0)? as u64),
                path: PathBuf::from(row.get::<_, String>(1)?),
                title: row.get(2)?,
                summary: seconds.map(|seconds| Summary { seconds, bpm }),
            })
        })?;
        Ok(entries.collect::<Result<_, _>>()?)
    }

    /// Stores everything about a track but its sound. Does nothing if it has left the library.
    pub fn record(&mut self, track: &Track) -> anyhow::Result<()> {
        let Summary { seconds, bpm } = Summary::of(track);
        let beats = track.grid.as_ref().map_or(&[][..], BeatGrid::beats);
        let beats = beats.iter().flat_map(|beat| beat.to_le_bytes());
        let id = track.id.0 as i64;
        let transaction = self.0.transaction()?;
        let known = transaction.execute(
            "UPDATE track SET seconds = ?2, bpm = ?3 WHERE id = ?1",
            params![id, seconds, bpm],
        )?;
        if known > 0 {
            transaction.execute(
                "INSERT OR REPLACE INTO outline VALUES (?1, ?2, ?3, ?4)",
                params![
                    id,
                    track.sample_rate,
                    track.len() as i64,
                    beats.collect::<Vec<_>>()
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// A track without its sound. `None` if it has not been read.
    pub fn outline(&self, id: TrackId) -> anyhow::Result<Option<Track>> {
        let mut query = self
            .0
            .prepare("SELECT sample_rate, length, beats FROM outline WHERE track = ?1")?;
        let outline = query.query_row([id.0 as i64], |row| {
            let beats = row.get::<_, Vec<u8>>(2)?;
            let beats = beats.as_chunks().0.iter().copied().map(f64::from_le_bytes);
            let grid = BeatGrid::new(beats.collect::<Vec<_>>());
            let length = row.get::<_, i64>(1)? as usize;
            Ok(Track::remembered(id, row.get(0)?, length, grid))
        });
        Ok(outline.optional()?)
    }
}

/// Positions in a library, valid until its entries are replaced.
#[derive(Default)]
pub struct Index {
    ids: HashMap<TrackId, usize>,
    exact: HashMap<Arc<str>, usize>,
    titles: Vec<Arc<str>>,
}

impl Index {
    pub fn new(entries: &[Entry]) -> Self {
        let mut index = Self::default();
        for (row, entry) in entries.iter().enumerate() {
            let title: Arc<str> = entry.title.to_lowercase().into();
            index.ids.entry(entry.id).or_insert(row);
            index.exact.entry(title.clone()).or_insert(row);
            index.titles.push(title);
        }
        index
    }

    pub fn row(&self, id: TrackId) -> Option<usize> {
        self.ids.get(&id).copied()
    }

    /// Prefer the first exact match, otherwise require a unique substring.
    pub fn titled<'a>(&self, entries: &'a [Entry], title: &str) -> anyhow::Result<&'a Entry> {
        let wanted = title.to_lowercase();
        if let Some(&row) = self.exact.get(wanted.as_str()) {
            return Ok(&entries[row]);
        }
        let mut matches = self
            .titles
            .iter()
            .zip(entries)
            .filter(|(name, _)| name.contains(&wanted))
            .map(|(_, entry)| entry);
        match (matches.next(), matches.next()) {
            (Some(entry), None) => Ok(entry),
            (None, _) => bail!("No track in the library is called {title}"),
            (Some(one), Some(two)) => bail!("{title} could be {} or {}", one.title, two.title),
        }
    }
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct File {
    path: PathBuf,
    /// Milliseconds since 1970.
    modified: i64,
}

impl File {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Unique to this version of the file, since an engine or a mix may still hold a track that has
    /// left the library.
    fn id(&self) -> i64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish() as i64
    }
}

/// The music file at `path`, or every one under that folder. Slow for large collections.
pub fn find(path: &Path) -> anyhow::Result<Vec<File>> {
    let mut files = Vec::new();
    walk(path, &mut |path, metadata| {
        if has_extension(path, &EXTENSIONS)
            && let Ok(modified) = metadata.modified()
            && let Ok(modified) = modified.duration_since(UNIX_EPOCH)
        {
            files.push(File {
                path: path.to_owned(),
                modified: modified.as_millis() as i64,
            });
        }
    })?;
    Ok(files)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MixFile {
    /// Its path in the folder it was found in, such as `summer/beach`.
    pub name: String,
    pub path: PathBuf,
}

pub fn find_mixes(folder: &Path) -> anyhow::Result<Vec<MixFile>> {
    let mut mixes = Vec::new();
    walk(folder, &mut |path, _| {
        if is_mix(path) {
            let name = path.strip_prefix(folder).unwrap_or(path);
            mixes.push(MixFile {
                name: name.with_extension("").to_string_lossy().into_owned(),
                path: path.to_owned(),
            });
        }
    })?;
    mixes.sort();
    Ok(mixes)
}

pub fn is_mix(path: &Path) -> bool {
    has_extension(path, &["dj"])
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str());
    extension.is_some_and(|extension| extensions.contains(&extension.to_lowercase().as_str()))
}

/// Visits the file at `path`, or every one under that folder.
fn walk(path: &Path, visit: &mut impl FnMut(&Path, &Metadata)) -> anyhow::Result<()> {
    let reading = || format!("reading {}", path.display());
    let metadata = fs::metadata(path).with_context(reading)?;
    if !metadata.is_dir() {
        visit(path, &metadata);
        return Ok(());
    }
    let mut open = Some(fs::read_dir(path).with_context(reading)?);
    // Paths, since the number of open folders is limited.
    let mut folders = Vec::new();
    while let Some(folder) = open {
        for entry in folder.flatten() {
            // Does not follow links, which may be broken or circular.
            match entry.metadata() {
                Ok(metadata) if metadata.is_dir() => folders.push(entry.path()),
                Ok(metadata) => visit(&entry.path(), &metadata),
                Err(_) => {}
            }
        }
        // Skip folders that are private or have just gone.
        open = iter::from_fn(|| folders.pop()).find_map(|folder| fs::read_dir(folder).ok());
    }
    Ok(())
}
