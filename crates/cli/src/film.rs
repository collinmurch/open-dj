//! Films a script, with its sound.

use anyhow::{Context as _, ensure};
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::{
    io::{Cursor, Write as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// Keeps one of this many frames.
const EVERY: u32 = 2;
/// Fits any window, centred.
const FIT: &str = "scale=1728:1080:force_original_aspect_ratio=decrease,pad=1728:1080:-1:-1";

pub struct Film {
    encoder: Child,
    /// The video, before its sound is added.
    silent: PathBuf,
    frames: u32,
}

impl Film {
    pub fn begin(folder: &Path, frames_per_second: u32) -> anyhow::Result<Self> {
        let silent = folder.join("silent.mp4");
        let encoder = ffmpeg()
            .args(["-f", "image2pipe", "-c:v", "ppm"])
            .args(["-framerate", &(frames_per_second / EVERY).to_string()])
            .args(["-i", "-", "-vf", FIT, "-pix_fmt", "yuv420p"])
            .arg(&silent)
            .stdin(Stdio::piped())
            .spawn()
            .context("films are made with ffmpeg; `brew install ffmpeg`")?;
        Ok(Self {
            encoder,
            silent,
            frames: 0,
        })
    }

    /// Call for every frame. Only draws those that are kept.
    pub fn show(&mut self, draw: impl FnOnce() -> anyhow::Result<RgbaImage>) -> anyhow::Result<()> {
        self.frames += 1;
        if !self.frames.is_multiple_of(EVERY) {
            return Ok(());
        }
        let mut frame = Cursor::new(Vec::new());
        DynamicImage::from(draw()?)
            .into_rgb8()
            .write_to(&mut frame, ImageFormat::Pnm)?;
        let film = self.encoder.stdin.as_mut().context("the film is over")?;
        Ok(film.write_all(frame.get_ref())?)
    }

    /// Adds the sound, and returns the film's path.
    pub fn end(mut self, sound: &Path) -> anyhow::Result<PathBuf> {
        drop(self.encoder.stdin.take());
        ensure!(self.encoder.wait()?.success(), "ffmpeg made no film");
        let film = self.silent.with_file_name("film.mp4");
        let made = ffmpeg()
            .arg("-i")
            .arg(&self.silent)
            .arg("-i")
            .arg(sound)
            .args(["-c:v", "copy", "-c:a", "aac", "-shortest"])
            .arg(&film)
            .status()?;
        ensure!(made.success(), "ffmpeg could not add the sound");
        std::fs::remove_file(self.silent)?;
        Ok(film)
    }
}

fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    command.args(["-loglevel", "error", "-y"]);
    command
}
