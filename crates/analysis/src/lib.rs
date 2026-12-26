mod decode;
mod grid;
mod waveform;

pub use decode::{Audio, EXTENSIONS, decode};
pub use grid::find_beats;
pub use waveform::Waveform;

use anyhow::Context as _;
use engine::{Track, TrackId};
use std::path::Path;

/// Everything a deck needs to play a file. What is `known` of it from before is not found again.
pub fn read(id: TrackId, path: &Path, known: Option<Track>) -> anyhow::Result<Track> {
    let audio = decode(path).with_context(|| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        format!("{name} could not be read")
    })?;
    let grid = known.map_or_else(|| find_beats(&audio), |known| known.grid);
    Ok(Track::new(id, audio.sample_rate, audio.frames, grid))
}
