use crate::{Audio, Drain, Feed, Outlet, Renderer, Route, bridge, output};
use anyhow::Context as _;
use cpal::{
    ErrorKind,
    traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _},
};
use engine::{Frame, Output};
use std::{
    mem,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

const LARGEST_RENDER: usize = 1024;

/// The machine's real sound devices, rendering one engine.
pub struct Speakers {
    source: Arc<Mutex<Source>>,
    playing: Mutex<Playing>,
}

/// What the main device's callback plays. The callback only ever tries this lock: it is held
/// elsewhere just long enough to swap a field, and missing it costs one silent block.
struct Source {
    renderer: Renderer,
    headphones: Headphones,
}

enum Headphones {
    Off,
    /// Another pair of channels on the main device.
    Pair(usize),
    /// A device of their own.
    Bridge(Feed),
}

#[derive(Default)]
struct Playing {
    route: Route,
    main: Option<Stream>,
    headphones: Option<Stream>,
}

struct Stream {
    _stream: cpal::Stream,
    device: String,
    sample_rate: f64,
    failed: Arc<AtomicBool>,
}

impl Stream {
    fn works(&self) -> bool {
        !self.failed.load(Ordering::Relaxed)
    }
}

impl Speakers {
    pub fn new(mut renderer: Renderer) -> Self {
        renderer.live = true;
        let source = Source {
            renderer,
            headphones: Headphones::Off,
        };
        Self {
            source: Arc::new(Mutex::new(source)),
            playing: Mutex::default(),
        }
    }

    fn open_main(&self, outlet: Option<&Outlet>) -> anyhow::Result<Stream> {
        let source = self.source.clone();
        let pair = outlet.map_or(0, |outlet| outlet.pair.into());
        let mut main = [Frame::default(); LARGEST_RENDER];
        let mut cue = [Frame::default(); LARGEST_RENDER];
        open(outlet, |sample_rate| {
            lock(&source).renderer.set_sample_rate(sample_rate);
            move |samples: &mut [f32], channels: usize| {
                samples.fill(0.0);
                let Ok(mut source) = source.try_lock() else {
                    return;
                };
                for block in samples.chunks_mut(channels * LARGEST_RENDER) {
                    let frames = block.len() / channels;
                    let (main, cue) = (&mut main[..frames], &mut cue[..frames]);
                    source.renderer.render(Output { main, cue });
                    write(block, channels, pair, main);
                    match &mut source.headphones {
                        Headphones::Off => {}
                        Headphones::Pair(pair) => write(block, channels, *pair, cue),
                        Headphones::Bridge(feed) => feed.push(cue),
                    }
                }
            }
        })
    }

    fn set_headphones(&self, headphones: Headphones) {
        let previous = mem::replace(&mut lock(&self.source).headphones, headphones);
        drop(previous);
    }
}

impl Audio for Speakers {
    fn outputs(&self) -> anyhow::Result<Vec<output::Output>> {
        let host = cpal::default_host();
        let default = host
            .default_output_device()
            .and_then(|device| device.id().ok());
        let mut outputs = Vec::new();
        for device in host.output_devices()? {
            // A device can vanish while being asked about.
            let (Ok(id), Ok(description), Ok(config)) = (
                device.id(),
                device.description(),
                device.default_output_config(),
            ) else {
                continue;
            };
            let pairs = (config.channels() / 2).max(1);
            outputs.extend((0..pairs).map(|pair| output::Output {
                outlet: Outlet {
                    device: id.to_string(),
                    pair,
                },
                name: match pairs {
                    1 => description.name().to_owned(),
                    _ => format!("{} {}/{}", description.name(), pair * 2 + 1, pair * 2 + 2),
                },
                is_default: pair == 0 && Some(&id) == default.as_ref(),
            }));
        }
        Ok(outputs)
    }

    fn play(&self, route: &Route) -> anyhow::Result<()> {
        let mut playing = lock(&self.playing);
        if playing.route.main != route.main || !playing.main.as_ref().is_some_and(Stream::works) {
            self.set_headphones(Headphones::Off);
            playing.headphones = None;
            playing.main = None;
            playing.main = Some(self.open_main(route.main.as_ref())?);
        }
        playing.route = route.clone();

        self.set_headphones(Headphones::Off);
        playing.headphones = None;
        let Some(outlet) = &route.headphones else {
            return Ok(());
        };
        let main = playing.main.as_ref().context("nothing is playing")?;
        if outlet.device == main.device {
            self.set_headphones(Headphones::Pair(outlet.pair.into()));
            return Ok(());
        }
        let from_rate = main.sample_rate;
        let mut feed = None;
        let stream = open(Some(outlet), |to_rate| {
            let (sender, drain) = bridge(from_rate, to_rate);
            feed = Some(sender);
            drained(drain, outlet.pair.into())
        })?;
        self.set_headphones(feed.map_or(Headphones::Off, Headphones::Bridge));
        playing.headphones = Some(stream);
        Ok(())
    }

    fn is_playing(&self) -> bool {
        let playing = lock(&self.playing);
        playing.main.as_ref().is_some_and(Stream::works)
            && playing.headphones.as_ref().is_none_or(Stream::works)
    }
}

fn drained(mut drain: Drain, pair: usize) -> impl FnMut(&mut [f32], usize) + Send + 'static {
    let mut sound = [Frame::default(); LARGEST_RENDER];
    move |samples, channels| {
        samples.fill(0.0);
        for block in samples.chunks_mut(channels * LARGEST_RENDER) {
            let sound = &mut sound[..block.len() / channels];
            drain.pull(sound);
            write(block, channels, pair, sound);
        }
    }
}

/// Starts a stream. `fill` is given the sample rate and returns the callback, which is given
/// interleaved samples and how many channels they have.
fn open<F: FnMut(&mut [f32], usize) + Send + 'static>(
    outlet: Option<&Outlet>,
    fill: impl FnOnce(f64) -> F,
) -> anyhow::Result<Stream> {
    let host = cpal::default_host();
    let device = match outlet {
        Some(outlet) => host.device_by_id(&outlet.device.parse()?),
        None => host.default_output_device(),
    };
    let device = device.context("the sound output is not connected")?;
    let config = device.default_output_config()?.config();
    let channels = usize::from(config.channels);
    let sample_rate = f64::from(config.sample_rate);
    let mut fill = fill(sample_rate);
    let failed = Arc::new(AtomicBool::new(false));
    let stream = device.build_output_stream(
        config,
        move |samples: &mut [f32], _: &cpal::OutputCallbackInfo| fill(samples, channels),
        {
            let failed = failed.clone();
            move |error: cpal::Error| {
                if matches!(
                    error.kind(),
                    ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated
                ) {
                    failed.store(true, Ordering::Relaxed);
                }
            }
        },
        None,
    )?;
    stream.play()?;
    Ok(Stream {
        _stream: stream,
        device: device.id()?.to_string(),
        sample_rate,
        failed,
    })
}

fn write(samples: &mut [f32], channels: usize, pair: usize, sound: &[Frame]) {
    for (out, frame) in samples.chunks_exact_mut(channels).zip(sound) {
        for (out, sample) in out.iter_mut().skip(pair * 2).zip(frame) {
            *out = *sample;
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
