use crate::{
    facts::{self, Facts},
    fixture::Fixture,
    raster::SoftwareRenderer,
};
use anyhow::{Context as _, ensure};
use app::{Control, DjView, KEYMAP};
use engine::{Frame, Output};
use gpui::{
    AppContext as _, Bounds, HeadlessAppContext, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, Size,
    WindowHandle, point, px, size,
};
use gpui_renderer_wgpu::CosmicTextSystem;
use host::{Renderer, link};
use library::Library;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const SAMPLE_RATE: u32 = 48_000;
const FRAMES_PER_SECOND: u32 = 60;
const AUDIO_PER_FRAME: usize = (SAMPLE_RATE / FRAMES_PER_SECOND) as usize;

const WINDOW: Size<Pixels> = size(px(1280.0), px(800.0));

#[derive(Clone, Debug)]
pub struct Options {
    /// Where recordings, screenshots and fixtures go.
    pub output: PathBuf,
    /// Draw with the graphics card instead of the software renderer.
    pub gpu: bool,
}

/// The real interface and engine, with time that moves only when told to.
pub struct Session {
    // Dropped before the app that owns it.
    window: WindowHandle<DjView>,
    cx: HeadlessAppContext,
    renderer: Renderer,
    main: Vec<Frame>,
    cue: Vec<Frame>,
    /// Where the most recent wait began in the recording.
    recent: usize,
    options: Options,
    size: Size<Pixels>,
}

impl Session {
    pub fn new(options: Options) -> anyhow::Result<Self> {
        fs::create_dir_all(&options.output)?;
        let text = Arc::new(CosmicTextSystem::new_without_system_fonts("IBM Plex Sans"));
        let gpu = options.gpu;
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(()), move || {
            if gpu {
                gpui_platform::current_headless_renderer()
            } else {
                Ok(Some(Box::new(SoftwareRenderer::default())))
            }
        });
        cx.update(|cx| app::load_fonts(cx))?;
        let (remote, renderer) = link(f64::from(SAMPLE_RATE));
        let library = Library::in_memory()?;
        let window = cx.open_window(WINDOW, |window, cx| {
            cx.new(|cx| DjView::new(remote, library, window, cx))
        })?;
        cx.simulate_window_scale_factor_change(window.into(), 1.0);
        let mut session = Self {
            window,
            cx,
            renderer,
            main: Vec::new(),
            cue: Vec::new(),
            recent: 0,
            options,
            size: WINDOW,
        };
        session.settle()?;
        Ok(session)
    }

    /// Replaces the library with synthetic tracks, through real files and a real scan.
    pub fn make_library(&mut self, fixtures: &[Fixture<'_>]) -> anyhow::Result<()> {
        let folder = self.options.output.join("music");
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        fs::create_dir_all(&folder)?;
        for fixture in fixtures {
            fixture.write(&folder)?;
        }
        self.open_folder(&folder)
    }

    pub fn open_folder(&mut self, folder: &Path) -> anyhow::Result<()> {
        ensure!(folder.is_dir(), "{} is not a folder", folder.display());
        self.window.update(&mut self.cx, |view, _, cx| {
            view.open_folder(folder.to_owned(), cx)
        })?;
        self.settle()
    }

    pub fn resize(&mut self, width: f32, height: f32) -> anyhow::Result<()> {
        self.size = size(px(width), px(height));
        let size = self.size;
        self.cx
            .update_window(self.window.into(), |_, window, _| window.resize(size))?;
        // GPUI's test window only reports a new size along with a scale factor.
        self.cx
            .simulate_window_scale_factor_change(self.window.into(), 1.0);
        self.settle()
    }

    pub fn key_down(&mut self, key: &str) -> anyhow::Result<()> {
        self.input(PlatformInput::KeyDown(KeyDownEvent {
            keystroke: keystroke(key)?,
            is_held: false,
            prefer_character_input: false,
        }))
    }

    pub fn key_up(&mut self, key: &str) -> anyhow::Result<()> {
        self.input(PlatformInput::KeyUp(KeyUpEvent {
            keystroke: keystroke(key)?,
        }))
    }

    pub fn click(&mut self, control: Control) -> anyhow::Result<()> {
        let at = self.bounds(control)?.center();
        self.mouse_down(at)?;
        self.mouse_up(at)
    }

    /// Grabs a slider where it is and moves it to `fraction` in a few steps, like a hand.
    pub fn drag(&mut self, control: Control, fraction: f32) -> anyhow::Result<()> {
        let bounds = self.bounds(control)?;
        let start = self
            .read(|view| control.fraction(view.snapshot()))?
            .with_context(|| format!("{control} does not slide"))?;
        let at = |fraction: f32| {
            if control.is_horizontal() {
                point(
                    bounds.left() + bounds.size.width * fraction,
                    bounds.center().y,
                )
            } else {
                point(
                    bounds.center().x,
                    bounds.bottom() - bounds.size.height * fraction,
                )
            }
        };
        let inside = |fraction: f32| at(fraction.clamp(0.01, 0.99));
        self.mouse_down(inside(start))?;
        for step in 1..=4u8 {
            let position = at(start + (fraction - start) * f32::from(step) / 4.0);
            self.input(PlatformInput::MouseMove(MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::default(),
            }))?;
        }
        self.mouse_up(at(fraction))
    }

    /// Lets time pass: sound is rendered and the interface redraws as it would live.
    pub fn wait(&mut self, seconds: f64) -> anyhow::Result<()> {
        self.recent = self.main.len();
        for _ in 0..(seconds * f64::from(FRAMES_PER_SECOND)).round() as usize {
            self.frame()?;
        }
        Ok(())
    }

    pub fn screenshot(&mut self) -> anyhow::Result<image::RgbaImage> {
        self.cx.capture_screenshot(self.window.into())
    }

    pub fn facts(&self) -> anyhow::Result<Facts> {
        let (main, cue) = self.recent_sound();
        self.read(|view| facts::gather(view, main, cue, f64::from(SAMPLE_RATE)))
    }

    /// Main and headphone sound from the most recent wait.
    pub fn recent_sound(&self) -> (&[Frame], &[Frame]) {
        (&self.main[self.recent..], &self.cue[self.recent..])
    }

    pub fn read<R>(&self, read: impl FnOnce(&DjView) -> R) -> anyhow::Result<R> {
        self.cx
            .read_window(&self.window, |view, cx| read(view.read(cx)))
    }

    pub fn output(&self) -> &Path {
        &self.options.output
    }

    pub fn save_recordings(&self) -> anyhow::Result<()> {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        for (name, sound) in [("main.wav", &self.main), ("cue.wav", &self.cue)] {
            let mut writer = hound::WavWriter::create(self.options.output.join(name), spec)?;
            for &sample in sound.iter().flatten() {
                writer.write_sample(sample)?;
            }
            writer.finalize()?;
        }
        Ok(())
    }

    /// Where a control is. Fails unless all of it is inside the window.
    pub fn bounds(&self, control: Control) -> anyhow::Result<Bounds<Pixels>> {
        let bounds = self
            .read(|view| view.bounds_of(control))?
            .with_context(|| format!("{control} is not on screen"))?;
        let window = Bounds::new(Point::default(), self.size);
        ensure!(
            bounds.is_contained_within(&window),
            "{control} runs off the screen: {bounds:?}"
        );
        Ok(bounds)
    }

    fn mouse_down(&mut self, position: Point<Pixels>) -> anyhow::Result<()> {
        self.input(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        }))
    }

    fn mouse_up(&mut self, position: Point<Pixels>) -> anyhow::Result<()> {
        self.input(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
        }))
    }

    fn input(&mut self, event: PlatformInput) -> anyhow::Result<()> {
        self.cx.update_window(self.window.into(), |_, window, cx| {
            window.dispatch_event(event, cx);
        })?;
        self.settle()
    }

    /// Finishes background work and shows its effect.
    fn settle(&mut self) -> anyhow::Result<()> {
        self.cx.run_until_parked();
        self.frame()
    }

    fn frame(&mut self) -> anyhow::Result<()> {
        let start = self.main.len();
        self.main.resize(start + AUDIO_PER_FRAME, Frame::default());
        self.cue.resize(start + AUDIO_PER_FRAME, Frame::default());
        self.renderer.render(Output {
            main: &mut self.main[start..],
            cue: &mut self.cue[start..],
        });
        self.cx.update_window(self.window.into(), |_, window, cx| {
            window.simulate_next_frame(cx);
        })?;
        self.cx.run_until_parked();
        Ok(())
    }
}

fn keystroke(key: &str) -> anyhow::Result<Keystroke> {
    let (name, _) = KEYMAP
        .iter()
        .find(|(name, _)| *name == key)
        .with_context(|| format!("{key:?} is not bound to anything; `dj map` lists the keys"))?;
    Ok(Keystroke::parse(name)?)
}
