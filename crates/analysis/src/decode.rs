use anyhow::{Context as _, anyhow, ensure};
use engine::Frame;
use std::{fs::File, path::Path};
use symphonia::core::{
    errors::Error,
    formats::{TrackType, probe::Hint},
    io::MediaSourceStream,
};

pub const EXTENSIONS: [&str; 7] = ["mp3", "flac", "wav", "m4a", "aac", "ogg", "oga"];

/// How many frames to make room for at most, as a damaged file may claim to be of any length.
const MOST_EXPECTED: usize = 1 << 26;

#[derive(Debug)]
pub struct Audio {
    pub sample_rate: f64,
    pub frames: Vec<Frame>,
}

/// Decodes to stereo. Mono is duplicated; channels past the second are dropped.
pub fn decode(path: &Path) -> anyhow::Result<Audio> {
    let file = File::open(path)?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .map_err(|_| anyhow!("it is damaged, or not a kind of audio that can be played"))?;
    let track = format
        .default_track(TrackType::Audio)
        .context("no audio track")?;
    let track_id = track.id;
    // Growing to over a hundred megabytes would leave as much again behind, freed but not reusable.
    let length = track.num_frames.unwrap_or_default();
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .context("no audio codec")?;
    let mut decoder =
        symphonia::default::get_codecs().make_audio_decoder(params, &Default::default())?;

    let mut sample_rate = None;
    let mut frames = Vec::with_capacity(usize::try_from(length)?.min(MOST_EXPECTED));
    let mut interleaved = Vec::<f32>::new();
    while let Some(packet) = format.next_packet()? {
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(Error::DecodeError(_)) => continue,
            Err(error) => return Err(error.into()),
        };
        sample_rate = Some(f64::from(decoded.spec().rate()));
        let channels = decoded.num_planes();
        decoded.copy_to_vec_interleaved(&mut interleaved);
        frames.extend(
            interleaved
                .chunks_exact(channels)
                .map(|samples| [samples[0], samples[1.min(channels - 1)]]),
        );
    }
    ensure!(!frames.is_empty(), "no audio");
    Ok(Audio {
        sample_rate: sample_rate.context("unknown sample rate")?,
        frames,
    })
}
