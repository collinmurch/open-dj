//! The track collection. Each call is one short unit of work, so a long job such as analysing
//! everything `pending` is cancelled by not asking for the next one.

use analysis::EXTENSIONS;
use anyhow::Context as _;
use engine::TrackId;
use rusqlite::{Connection, params};
use std::{
    fs,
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

#[derive(Debug)]
pub struct Library(Connection);

impl Library {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> anyhow::Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(connection: Connection) -> anyhow::Result<Self> {
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS track (
                id INTEGER PRIMARY KEY,
                path TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                modified INTEGER NOT NULL,
                seconds REAL,
                bpm REAL
            ) STRICT",
        )?;
        Ok(Self(connection))
    }

    /// Makes the library mirror `folder`. Unchanged files keep their analysis.
    pub fn scan(&mut self, folder: &Path) -> anyhow::Result<()> {
        let mut files = Vec::new();
        collect(folder, &mut files)?;
        let transaction = self.0.transaction()?;
        transaction.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS seen (path TEXT PRIMARY KEY); DELETE FROM seen",
        )?;
        for (path, modified) in files {
            let title = path.file_stem().unwrap_or_default().to_string_lossy();
            let path = path.to_str().context("file name is not UTF-8")?;
            transaction.execute("INSERT INTO seen VALUES (?1)", [path])?;
            transaction.execute(
                "INSERT INTO track (path, title, modified) VALUES (?1, ?2, ?3)
                 ON CONFLICT (path) DO UPDATE
                 SET modified = excluded.modified, seconds = NULL, bpm = NULL
                 WHERE modified <> excluded.modified",
                params![path, title, modified],
            )?;
        }
        transaction.execute(
            "DELETE FROM track WHERE path NOT IN (SELECT path FROM seen)",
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

    pub fn record(&self, id: TrackId, summary: Summary) -> anyhow::Result<()> {
        self.0.execute(
            "UPDATE track SET seconds = ?2, bpm = ?3 WHERE id = ?1",
            params![id.0 as i64, summary.seconds, summary.bpm],
        )?;
        Ok(())
    }
}

fn collect(folder: &Path, files: &mut Vec<(PathBuf, i64)>) -> anyhow::Result<()> {
    for entry in fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect(&path, files)?;
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| EXTENSIONS.contains(&extension.to_lowercase().as_str()))
        {
            let modified = entry.metadata()?.modified()?.duration_since(UNIX_EPOCH)?;
            files.push((path, modified.as_millis() as i64));
        }
    }
    Ok(())
}
