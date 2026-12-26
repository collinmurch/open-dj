//! The track collection: what is in it, and what has been learned about each track.

use analysis::EXTENSIONS;
use anyhow::{Context as _, bail};
use engine::{BeatGrid, Track, TrackId};
use rusqlite::{Connection, OptionalExtension as _, params};
use std::{
    fs::{self, Metadata},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    iter,
    path::{Path, PathBuf},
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

    /// Makes the library hold exactly `files`. Unchanged ones keep their analysis. One that has
    /// changed is another track.
    pub fn replace(&mut self, files: &[File]) -> anyhow::Result<()> {
        self.take_in(
            files,
            "DELETE FROM track WHERE (path, modified) NOT IN (SELECT path, modified FROM seen)",
        )
    }

    /// Makes the library hold `files` too.
    pub fn add(&mut self, files: &[File]) -> anyhow::Result<()> {
        self.take_in(
            files,
            "DELETE FROM track WHERE path IN (SELECT path FROM seen)
             AND (path, modified) NOT IN (SELECT path, modified FROM seen)",
        )
    }

    /// Adds `files`, which are `seen` by the statement that first removes what they leave no place for.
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

    /// Remembers all there is to know about a track besides its sound. Does nothing if it is no
    /// longer in the library.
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

/// The track with this title, or the only one with it as a part of its title.
pub fn titled<'a>(entries: &'a [Entry], title: &str) -> anyhow::Result<&'a Entry> {
    let wanted = title.to_lowercase();
    let titled = |entry: &&Entry| entry.title.to_lowercase() == wanted;
    if let Some(entry) = entries.iter().find(titled) {
        return Ok(entry);
    }
    let like = |entry: &&Entry| entry.title.to_lowercase().contains(&wanted);
    let mut entries = entries.iter().filter(like);
    match (entries.next(), entries.next()) {
        (Some(entry), None) => Ok(entry),
        (None, _) => bail!("No track in the library is called {title}"),
        (Some(one), Some(two)) => bail!("{title} could be {} or {}", one.title, two.title),
    }
}

/// A music file, as it was when found.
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

    /// Of the track in the file as it is now, and of no other ever, as an engine or a mix may still
    /// have one that has gone from the library.
    fn id(&self) -> i64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish() as i64
    }
}

/// The music file at `path`, or every one in that folder and the folders within it. Slow for large
/// collections.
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

/// A mix, written down in a file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MixFile {
    /// Where it is in the folder it was found in, such as `summer/beach`.
    pub name: String,
    pub path: PathBuf,
}

/// Every mix in `folder` and the folders within it, by name.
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

/// Visits the file at `path`, or every one in that folder and the folders within it.
fn walk(path: &Path, visit: &mut impl FnMut(&Path, &Metadata)) -> anyhow::Result<()> {
    let reading = || format!("reading {}", path.display());
    let metadata = fs::metadata(path).with_context(reading)?;
    if !metadata.is_dir() {
        visit(path, &metadata);
        return Ok(());
    }
    let mut open = Some(fs::read_dir(path).with_context(reading)?);
    // By path, as only so many can be open at once.
    let mut folders = Vec::new();
    while let Some(folder) = open {
        for entry in folder.flatten() {
            // Of a link itself, not of what it leads to, which may be missing or lead back here.
            match entry.metadata() {
                Ok(metadata) if metadata.is_dir() => folders.push(entry.path()),
                Ok(metadata) => visit(&entry.path(), &metadata),
                Err(_) => {}
            }
        }
        // One that is private, or has just gone, must not hide all the others.
        open = iter::from_fn(|| folders.pop()).find_map(|folder| fs::read_dir(folder).ok());
    }
    Ok(())
}
