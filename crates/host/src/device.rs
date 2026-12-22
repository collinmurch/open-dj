use crate::{Remote, link};
use anyhow::Context as _;
use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use engine::{Frame, Output};

const LARGEST_RENDER: usize = 1024;

/// The system's default output, playing for as long as this is held.
pub struct Device {
    _stream: cpal::Stream,
}

impl Device {
    /// Main plays on channels 1 and 2, headphones on 3 and 4 where the interface has them.
    pub fn open(
        mut on_error: impl FnMut(String) + Send + 'static,
    ) -> anyhow::Result<(Self, Remote)> {
        let device = cpal::default_host()
            .default_output_device()
            .context("no audio output device")?;
        let config = device.default_output_config()?.config();
        let channels = usize::from(config.channels);
        let (remote, mut renderer) = link(f64::from(config.sample_rate));
        renderer.live = true;

        let mut main = [Frame::default(); LARGEST_RENDER];
        let mut cue = [Frame::default(); LARGEST_RENDER];
        let stream = device.build_output_stream(
            config,
            move |samples: &mut [f32], _| {
                for block in samples.chunks_mut(channels * LARGEST_RENDER) {
                    let frames = block.len() / channels;
                    let (main, cue) = (&mut main[..frames], &mut cue[..frames]);
                    renderer.render(Output { main, cue });
                    for ((out, main), cue) in block.chunks_exact_mut(channels).zip(main).zip(cue) {
                        let buses = [main[0], main[1], cue[0], cue[1]];
                        out.fill(0.0);
                        out.iter_mut().zip(buses).for_each(|(out, bus)| *out = bus);
                    }
                }
            },
            move |error| on_error(error.to_string()),
            None,
        )?;
        stream.play()?;
        Ok((Self { _stream: stream }, remote))
    }
}
