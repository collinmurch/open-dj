mod decode;
mod grid;
mod waveform;

pub use decode::{Audio, EXTENSIONS, decode};
pub use grid::find_beats;
pub use waveform::Waveform;

use anyhow::Context as _;
use engine::{Track, TrackId};
use std::{path::Path, sync::Arc};

/// Everything a deck needs to play and draw a file.
#[derive(Clone, Debug)]
pub struct Analyzed {
    pub track: Arc<Track>,
    pub waveform: Arc<Waveform>,
}

pub fn analyze(id: TrackId, path: &Path) -> anyhow::Result<Analyzed> {
    let audio = decode(path).with_context(|| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        format!("{name} could not be read")
    })?;
    let waveform = Arc::new(Waveform::new(&audio));
    let track = Arc::new(Track {
        id,
        sample_rate: audio.sample_rate,
        grid: find_beats(&audio),
        frames: audio.frames.into(),
    });
    Ok(Analyzed { track, waveform })
}
