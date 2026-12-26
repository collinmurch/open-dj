use anyhow::{Context as _, anyhow, ensure};
use engine::Frame;
use std::{fs::File, path::Path, thread};
use symphonia::core::{
    codecs::audio::AudioDecoder,
    errors::Error,
    formats::{FormatReader, SeekMode, SeekTo, TrackType, probe::Hint},
    io::MediaSourceStream,
    packet::Packet,
    units::Timestamp,
};

pub const EXTENSIONS: [&str; 7] = ["mp3", "flac", "wav", "m4a", "aac", "ogg", "oga"];

/// How many frames to make room for at most, as a damaged file may claim to be of any length.
const MOST_EXPECTED: usize = 1 << 26;
/// How many parts of a file are decoded at once, unless it is shorter than so many frames of each.
const PARTS: usize = 8;
const SHORTEST_PART: usize = 1 << 18;
/// How many frames to begin before a part, as each packet may depend on some before it.
const RUN_UP: usize = 1 << 14;

#[derive(Debug)]
pub struct Audio {
    pub sample_rate: f64,
    pub frames: Vec<Frame>,
}

/// Decodes to stereo. Mono is duplicated; channels past the second are dropped.
pub fn decode(path: &Path) -> anyhow::Result<Audio> {
    let mut source = Source::open(path)?;
    let length = source.length;
    if (PARTS * SHORTEST_PART..=MOST_EXPECTED).contains(&length)
        && let Some(audio) = decode_in_parts(path, length)
    {
        return Ok(audio);
    }
    // Growing to over a hundred megabytes would leave as much again behind, freed but not reusable.
    let mut frames = Vec::with_capacity(length.min(MOST_EXPECTED));
    let mut sample_rate = None;
    while let Some(packet) = source.next_packet()? {
        match source.decode(&packet) {
            Ok((rate, decoded)) => {
                sample_rate = Some(rate);
                frames.extend(decoded);
            }
            Err(Error::DecodeError(_)) => {}
            Err(error) => return Err(error.into()),
        }
    }
    ensure!(!frames.is_empty(), "no audio");
    Ok(Audio {
        sample_rate: sample_rate.context("unknown sample rate")?,
        frames,
    })
}

/// `None` unless the file is all it says it is, as only then do the parts meet.
fn decode_in_parts(path: &Path, length: usize) -> Option<Audio> {
    let mut frames = vec![Frame::default(); length];
    let size = length.div_ceil(PARTS);
    let sample_rate = thread::scope(|scope| {
        let parts = frames.chunks_mut(size).enumerate();
        let parts = parts.map(|(index, part)| {
            let is_last = index + 1 == PARTS;
            scope.spawn(move || Source::open(path).ok()?.fill(index * size, part, is_last))
        });
        let parts = parts.collect::<Vec<_>>();
        let rates = parts.into_iter().map(|part| part.join().ok()?);
        rates.reduce(|one, other| one.filter(|_| one == other))?
    })?;
    Some(Audio {
        sample_rate,
        frames,
    })
}

/// A file being read.
struct Source {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    /// In frames, or 0 if it does not say.
    length: usize,
    interleaved: Vec<f32>,
}

impl Source {
    fn open(path: &Path) -> anyhow::Result<Self> {
        let file = File::open(path)?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
            hint.with_extension(extension);
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, Default::default(), Default::default())
            .map_err(|_| anyhow!("it is damaged, or not a kind of audio that can be played"))?;
        let track = format
            .default_track(TrackType::Audio)
            .context("no audio track")?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .context("no audio codec")?;
        Ok(Self {
            decoder: symphonia::default::get_codecs()
                .make_audio_decoder(params, &Default::default())?,
            track: track.id,
            length: usize::try_from(track.num_frames.unwrap_or_default())?,
            interleaved: Vec::new(),
            format,
        })
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, Error> {
        loop {
            let packet = self.format.next_packet()?;
            if packet
                .as_ref()
                .is_none_or(|packet| packet.track_id == self.track)
            {
                return Ok(packet);
            }
        }
    }

    /// The sample rate and frames of a packet.
    fn decode(
        &mut self,
        packet: &Packet,
    ) -> Result<(f64, impl ExactSizeIterator<Item = Frame>), Error> {
        let decoded = self.decoder.decode(packet)?;
        let channels = decoded.num_planes();
        decoded.copy_to_vec_interleaved(&mut self.interleaved);
        let frames = self.interleaved.chunks_exact(channels);
        let frames = frames.map(move |samples| [samples[0], samples[1.min(channels - 1)]]);
        Ok((f64::from(decoded.spec().rate()), frames))
    }

    /// Decodes the part of the file from `start` that `part` has room for. Returns the sample rate, or
    /// `None` if that is not exactly what is there.
    fn fill(mut self, start: usize, part: &mut [Frame], is_last: bool) -> Option<f64> {
        let mut at = 0;
        if start > 0 {
            let to = SeekTo::Timestamp {
                ts: Timestamp::new((start - RUN_UP) as i64),
                track_id: self.track,
            };
            let found = self.format.seek(SeekMode::Accurate, to).ok()?;
            at = usize::try_from(found.actual_ts.get()).ok()?;
            self.decoder.reset();
        }
        let end = start + part.len();
        let mut sample_rate = None;
        while at < end || is_last {
            let Some(packet) = self.next_packet().ok()? else {
                break;
            };
            let (rate, frames) = self.decode(&packet).ok()?;
            sample_rate = Some(rate);
            let before = start.saturating_sub(at);
            let room = part.iter_mut().skip(at.saturating_sub(start));
            at += frames.len();
            for (place, frame) in room.zip(frames.skip(before)) {
                *place = frame;
            }
        }
        sample_rate.filter(|_| at == end || !is_last && at > end)
    }
}
