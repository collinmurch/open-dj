use crate::{
    desk::Desk,
    facts::{self, Facts, Heard},
    film::Film,
    fixture::Fixture,
    raster::SoftwareRenderer,
    stage::Stage,
};
use anyhow::{Context as _, bail, ensure};
use app::{Assets, Control, DjView, KEYMAP, Line, Parts};
use desktop::MediaKey;
use engine::{Frame, Output};
use gpui::{
    App, AppContext as _, Bounds, Empty, ExternalPaths, FileDropEvent, HeadlessAppContext,
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, OwnedMenuItem, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent,
    ScrollSource, Size, TouchPhase, WindowHandle, point, px, size,
};
use gpui_platform_apple::AppleTextSystem;
use host::{Renderer, link};
use image::RgbaImage;
use library::Library;
use std::{
    fs, mem,
    path::{self, Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const SAMPLE_RATE: u32 = 48_000;
const FRAMES_PER_SECOND: u32 = 60;
const AUDIO_PER_FRAME: usize = (SAMPLE_RATE / FRAMES_PER_SECOND) as usize;
const WINDOW: Size<Pixels> = size(px(1280.0), px(800.0));
const SETTINGS: &str = "settings.toml";

/// The real interface and engine, with time that moves only when told to.
pub struct Session {
    // Dropped before the app that owns it.
    window: WindowHandle<DjView>,
    cx: HeadlessAppContext,
    renderer: Renderer,
    stage: Arc<Stage>,
    desk: Arc<Desk>,
    /// What reached each output since the session began.
    main: Vec<Frame>,
    headphones: Vec<Frame>,
    /// Where the most recent stretch of time began in those.
    recent: usize,
    size: Size<Pixels>,
    pointer: Point<Pixels>,
    pressed: bool,
    /// A file from another app is in hand.
    is_bringing: bool,
    is_redrawing: bool,
    output: PathBuf,
    film: Option<Film>,
}

impl Session {
    /// Starts as if on a new machine, but for music of its own. Recordings, screenshots and files go
    /// in `output`.
    pub fn new(output: PathBuf) -> anyhow::Result<Self> {
        let output = path::absolute(output)?;
        if output.exists() {
            fs::remove_dir_all(&output)?;
        }
        let music = output.join("music");
        fs::create_dir_all(&music)?;
        let settings = format!("library.folder = '{}'", music.display());
        fs::write(output.join(SETTINGS), settings)?;
        let stage = Arc::new(Stage::default());
        stage.plug("Speakers", 2);
        stage.plug("Headset", 2);
        let desk = Arc::new(Desk::default());
        let (cx, window, renderer) = start(&output, stage.clone(), desk.clone())?;
        let mut session = Self {
            window,
            cx,
            renderer,
            stage,
            desk,
            main: Vec::new(),
            headphones: Vec::new(),
            recent: 0,
            size: WINDOW,
            pointer: Point::default(),
            pressed: false,
            is_bringing: false,
            is_redrawing: false,
            output,
            film: None,
        };
        session.settle()?;
        Ok(session)
    }

    /// Quits and opens again, with the same files and devices.
    pub fn restart(&mut self) -> anyhow::Result<()> {
        let (cx, window, renderer) = start(&self.output, self.stage.clone(), self.desk.clone())?;
        self.window = window;
        self.cx = cx;
        self.renderer = renderer;
        self.size = WINDOW;
        self.pressed = false;
        self.is_bringing = false;
        self.settle()
    }

    /// Replaces the library with synthetic tracks, through real files and a real scan.
    pub fn make_library(&mut self, fixtures: &[Fixture<'_>]) -> anyhow::Result<()> {
        let folder = self.output.join("music");
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        fs::create_dir_all(&folder)?;
        thread::scope(|scope| {
            let folder = &folder;
            let writers = fixtures
                .iter()
                .map(|fixture| scope.spawn(move || fixture.write(folder)))
                .collect::<Vec<_>>();
            writers
                .into_iter()
                .try_for_each(|writer| writer.join().expect("a writer panicked").map(drop))
        })?;
        self.open_folder(&folder)
    }

    /// Makes a synthetic track that is not in the library.
    pub fn make_track(&self, fixture: &Fixture<'_>) -> anyhow::Result<PathBuf> {
        let folder = self.output.join("elsewhere");
        fs::create_dir_all(&folder)?;
        fixture.write(&folder)
    }

    pub fn open_folder(&mut self, folder: &Path) -> anyhow::Result<()> {
        ensure!(folder.is_dir(), "{} is not a folder", folder.display());
        self.window.update(&mut self.cx, |view, _, cx| {
            view.open_folder(folder.to_owned(), cx);
        })?;
        self.settle()
    }

    /// Opens a mix and starts it.
    pub fn play_mix(&mut self, path: &Path) -> anyhow::Result<()> {
        self.window.update(&mut self.cx, |view, _, cx| {
            view.play_mix(path.to_owned(), cx);
        })?;
        self.settle()
    }

    /// Saves other settings from another app, then comes back to this one.
    pub fn change_settings(&mut self, text: &str) -> anyhow::Result<()> {
        fs::write(self.output.join(SETTINGS), text)?;
        let elsewhere = self.cx.open_window(WINDOW, |_, cx| cx.new(|_| Empty))?;
        for window in [elsewhere.into(), self.window.into()] {
            self.cx
                .update_window(window, |_, window, _| window.activate_window())?;
            self.cx.run_until_parked();
        }
        elsewhere.update(&mut self.cx, |_, window, _| window.remove_window())?;
        self.settle()
    }

    /// Chooses an item from the menu bar, by the names that lead to it.
    pub fn choose(&mut self, names: &[&str]) -> anyhow::Result<()> {
        let [names @ .., name] = names else {
            bail!("no menu item is named");
        };
        let item = self
            .cx
            .read_window(&self.window, |_, cx| menu_items(cx, names))??
            .into_iter()
            .find(|item| matches!(item, OwnedMenuItem::Action { name: one, .. } if one == name));
        let Some(OwnedMenuItem::Action {
            action, disabled, ..
        }) = item
        else {
            bail!("no {name} in the menu");
        };
        ensure!(!disabled, "{name} cannot be chosen now");
        self.cx.update_window(self.window.into(), |_, window, cx| {
            window.dispatch_action(action, cx);
        })?;
        self.settle()
    }

    /// Performs lines of a mix, letting time pass until they are done.
    pub fn perform(&mut self, lines: Vec<Line>) -> anyhow::Result<()> {
        ensure!(
            !self.read(DjView::is_performing)?,
            "a mix is being performed, which this would end"
        );
        self.window
            .update(&mut self.cx, |view, _, cx| view.perform(lines, cx))?;
        self.finish_performing(false)
    }

    /// Lets time pass until nothing is left to perform. `unseen`, nothing is drawn meanwhile, as when
    /// the window is hidden: the sound is the same, and sooner ready.
    pub fn finish_performing(&mut self, unseen: bool) -> anyhow::Result<()> {
        /// Nothing changing for this long, it is waiting for what will not come.
        const STUCK_SECONDS: u32 = 30;
        self.recent = self.main.len();
        let mut quiet = 0;
        while self.read(DjView::is_performing)? {
            if unseen {
                self.pass_time();
            } else {
                self.frame()?;
            }
            let sounding = self.main[self.main.len() - AUDIO_PER_FRAME..]
                .iter()
                .any(|frame| *frame != Frame::default());
            quiet = if sounding { 0 } else { quiet + 1 };
            ensure!(
                quiet < STUCK_SECONDS * FRAMES_PER_SECOND,
                "it goes on waiting, but nothing is to be heard"
            );
        }
        match self.read(|view| view.problem())? {
            Some(problem) => bail!("{problem}"),
            None => Ok(()),
        }
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    pub fn resize(&mut self, width: f32, height: f32, scale: f32) -> anyhow::Result<()> {
        self.size = size(px(width), px(height));
        let size = self.size;
        self.cx
            .update_window(self.window.into(), |_, window, _| window.resize(size))?;
        // GPUI's test window only reports a new size along with a scale factor.
        self.cx
            .simulate_window_scale_factor_change(self.window.into(), scale);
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

    /// Moves the pointer over a control.
    pub fn hover(&mut self, control: Control) -> anyhow::Result<()> {
        let target = self.bounds(control)?.center();
        self.move_to(target)
    }

    pub fn click(&mut self, control: Control, count: usize) -> anyhow::Result<()> {
        self.hover(control)?;
        for count in 1..=count {
            self.press(count)?;
            self.lift(count)?;
        }
        Ok(())
    }

    /// Presses the mouse button on a control and keeps it down.
    pub fn grab(&mut self, control: Control) -> anyhow::Result<()> {
        self.hover(control)?;
        self.press(1)
    }

    pub fn release(&mut self) -> anyhow::Result<()> {
        if mem::take(&mut self.is_bringing) {
            let position = self.pointer;
            return self.input(PlatformInput::FileDrop(FileDropEvent::Submit { position }));
        }
        ensure!(self.pressed, "nothing is held");
        self.lift(1)
    }

    /// Drags a file in from another app, as far as a control, and keeps hold of it.
    pub fn bring_file(&mut self, path: PathBuf, control: Control) -> anyhow::Result<()> {
        let position = self.bounds(control)?.center();
        self.pointer = position;
        let paths = ExternalPaths([path].into_iter().collect());
        for event in [
            FileDropEvent::Entered { position, paths },
            FileDropEvent::Pending { position },
        ] {
            self.input(PlatformInput::FileDrop(event))?;
        }
        self.is_bringing = true;
        Ok(())
    }

    pub fn press_media_key(&mut self, key: MediaKey) -> anyhow::Result<()> {
        self.desk.press(key);
        self.settle()
    }

    /// Moves the pointer, steadily, while time passes.
    pub fn move_by(&mut self, (right, up): (f32, f32), seconds: f64) -> anyhow::Result<()> {
        self.recent = self.main.len();
        let steps = (seconds * f64::from(FRAMES_PER_SECOND)).round().max(1.0) as u16;
        for _ in 0..steps {
            let step = point(px(right / f32::from(steps)), px(-up / f32::from(steps)));
            self.move_to(self.pointer + step)?;
        }
        Ok(())
    }

    /// Slides two fingers on the trackpad and lifts them. Like a real one, it then coasts.
    pub fn swipe(
        &mut self,
        (right, up): (f32, f32),
        seconds: f64,
        shift: bool,
    ) -> anyhow::Result<()> {
        const COASTING: u16 = 5;
        self.recent = self.main.len();
        let steps = (seconds * f64::from(FRAMES_PER_SECOND)).round().max(1.0) as u16;
        let step = point(px(right / f32::from(steps)), px(-up / f32::from(steps)));
        let mut scroll = |delta, touch_phase| {
            self.input(PlatformInput::Scroll(ScrollEvent {
                position: self.pointer,
                delta: ScrollDelta::Pixels(delta),
                modifiers: Modifiers {
                    shift,
                    ..Modifiers::default()
                },
                touch_phase,
                source: ScrollSource::Pointer,
            }))
        };
        scroll(Point::default(), TouchPhase::Started)?;
        (0..steps).try_for_each(|_| scroll(step, TouchPhase::Moved))?;
        scroll(Point::default(), TouchPhase::Ended)?;
        (0..COASTING).try_for_each(|_| scroll(step, TouchPhase::Moved))
    }

    /// Takes a slider's handle and moves it to `fraction` in a few steps, like a hand.
    pub fn slide(&mut self, control: Control, fraction: f32) -> anyhow::Result<()> {
        self.bounds(control)?;
        let start = self
            .read(|view| control.fraction(view.snapshot()))?
            .with_context(|| format!("{control} does not slide"))?;
        let at = |session: &Self, fraction: f32| {
            session
                .read(|view| view.point_on(control, fraction))?
                .with_context(|| format!("{control} is not on screen"))
        };
        let handle = at(self, start)?;
        self.move_to(handle)?;
        self.press(1)?;
        for step in 1..=4u8 {
            let target = at(self, start + (fraction - start) * f32::from(step) / 4.0)?;
            self.move_to(target)?;
        }
        self.release()
    }

    /// Lets time pass: sound is rendered and the interface redraws as it would live.
    pub fn wait(&mut self, seconds: f64) -> anyhow::Result<()> {
        self.recent = self.main.len();
        for _ in 0..(seconds * f64::from(FRAMES_PER_SECOND)).round() as usize {
            self.frame()?;
        }
        Ok(())
    }

    /// Of the whole window, or only as much of it as has all of `controls`.
    pub fn screenshot(&mut self, controls: &[Control]) -> anyhow::Result<RgbaImage> {
        const AROUND: Pixels = px(8.0);

        let shot = self.cx.capture_screenshot(self.window.into())?;
        let bounds = controls.iter().map(|control| self.bounds(*control));
        let bounds = bounds.collect::<anyhow::Result<Vec<_>>>()?.into_iter();
        let Some(area) = bounds.reduce(|all, one| all.union(&one)) else {
            return Ok(shot);
        };
        let window = Bounds::new(Point::default(), self.size);
        let area = area.dilate(AROUND).intersect(&window);
        let scale = shot.width() as f32 / f32::from(self.size.width);
        let pixels = |length: Pixels| (f32::from(length) * scale).round() as u32;
        let (at, size) = (area.origin.map(pixels), area.size.map(pixels));
        Ok(image::imageops::crop_imm(&shot, at.x, at.y, size.width, size.height).to_image())
    }

    /// Keeps what is on screen from now on, for `save_recordings`.
    pub fn begin_film(&mut self) -> anyhow::Result<()> {
        self.film = Some(Film::begin(&self.output, FRAMES_PER_SECOND)?);
        // It is as long as its sound.
        self.main.clear();
        self.headphones.clear();
        self.recent = 0;
        Ok(())
    }

    pub fn facts(&self) -> anyhow::Result<Facts> {
        let heard = self.heard();
        let mut facts = self.read(|view| facts::gather(view, &heard, self.is_redrawing))?;
        let edited = self.desk.edited();
        let edited = edited.as_ref().and_then(|path| path.file_name()?.to_str());
        facts.insert("edited".into(), edited.into());
        let playing = self.desk.playing();
        let state = playing.as_ref().map(|playing| match playing.is_paused {
            true => "paused",
            false => "playing",
        });
        facts.insert("media.state".into(), state.into());
        let title = playing.as_ref().map(|playing| playing.title.as_str());
        facts.insert("media.title".into(), title.into());
        Ok(facts)
    }

    /// The sound from the most recent stretch of time.
    pub fn heard(&self) -> Heard<'_> {
        Heard {
            main: &self.main[self.recent..],
            headphones: &self.headphones[self.recent..],
            sample_rate: f64::from(SAMPLE_RATE),
        }
    }

    pub fn read<R>(&self, read: impl FnOnce(&DjView) -> R) -> anyhow::Result<R> {
        self.cx
            .read_window(&self.window, |view, cx| read(view.read(cx)))
    }

    pub fn output(&self) -> &Path {
        &self.output
    }

    pub fn save_recordings(&mut self) -> anyhow::Result<()> {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        for (name, sound) in [
            ("main.wav", &self.main),
            ("headphones.wav", &self.headphones),
        ] {
            let mut writer = hound::WavWriter::create(self.output.join(name), spec)?;
            for &sample in sound.iter().flatten() {
                writer.write_sample(sample)?;
            }
            writer.finalize()?;
        }
        if let Some(film) = self.film.take() {
            let film = film.end(&self.output.join("main.wav"))?;
            println!("{}", film.display());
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
            bounds.union(&window) == window,
            "{control} runs off the screen: {bounds:?}"
        );
        Ok(bounds)
    }

    fn move_to(&mut self, position: Point<Pixels>) -> anyhow::Result<()> {
        self.pointer = position;
        self.input(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: self.pressed.then_some(MouseButton::Left),
            modifiers: Modifiers::default(),
        }))
    }

    fn press(&mut self, click_count: usize) -> anyhow::Result<()> {
        self.pressed = true;
        self.input(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: self.pointer,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        }))
    }

    fn lift(&mut self, click_count: usize) -> anyhow::Result<()> {
        self.pressed = false;
        self.input(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: self.pointer,
            modifiers: Modifiers::default(),
            click_count,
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
        // The engine has yet to hear of any of it, and what is on screen has to be right even so.
        ensure!(
            self.read(DjView::shows_every_track)?,
            "a deck has a track, but its waveform is not shown"
        );
        self.frame()?;
        Ok(())
    }

    /// One screen's worth of time. Returns how long the screen took to draw on this machine.
    fn frame(&mut self) -> anyhow::Result<Duration> {
        self.pass_time();
        let started = Instant::now();
        let window = self.window.into();
        let callbacks = self
            .cx
            .update_window(window, |_, window, cx| window.simulate_next_frame(cx))?;
        self.is_redrawing = callbacks > 0;
        self.cx.run_until_parked();
        let took = started.elapsed();
        if let Some(film) = &mut self.film {
            film.show(|| self.cx.capture_screenshot(window))?;
        }
        Ok(took)
    }

    /// As long as a screen lasts, in which sound is played.
    fn pass_time(&mut self) {
        let start = self.main.len();
        let end = start + AUDIO_PER_FRAME;
        self.main.resize(end, Frame::default());
        self.headphones.resize(end, Frame::default());
        self.renderer.render(Output {
            main: &mut self.main[start..],
            cue: &mut self.headphones[start..],
        });
        if !self.stage.has_headphones() {
            self.headphones[start..].fill(Frame::default());
        }
        self.cx
            .advance_clock(Duration::from_secs(1) / FRAMES_PER_SECOND);
        self.cx.run_until_parked();
    }

    /// How long each of the next `count` screens takes to draw.
    pub fn time_frames(&mut self, count: usize) -> anyhow::Result<Vec<Duration>> {
        (0..count).map(|_| self.frame()).collect()
    }
}

fn start(
    output: &Path,
    stage: Arc<Stage>,
    desk: Arc<Desk>,
) -> anyhow::Result<(HeadlessAppContext, WindowHandle<DjView>, Renderer)> {
    let text = Arc::new(AppleTextSystem::new());
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), || {
        Ok(Some(Box::new(SoftwareRenderer::default())))
    });
    cx.update(|cx| app::init(output.join(SETTINGS), cx))?;
    let (remote, renderer) = link(f64::from(SAMPLE_RATE));
    let parts = Parts {
        remote,
        audio: stage,
        desktop: desk,
        library: Library::open(&output.join("library.db"))?,
        home: output.to_owned(),
        state_path: output.join("state.json"),
    };
    let window = cx.open_window(WINDOW, |window, cx| {
        cx.new(|cx| DjView::new(parts, window, cx))
    })?;
    cx.simulate_window_scale_factor_change(window.into(), 1.0);
    Ok((cx, window, renderer))
}

/// What is in the menu that `names` lead to.
fn menu_items(cx: &App, names: &[&str]) -> anyhow::Result<Vec<OwnedMenuItem>> {
    let menus = cx.get_menus().unwrap_or_default().into_iter();
    let mut items = menus.map(OwnedMenuItem::Submenu).collect::<Vec<_>>();
    for name in names {
        let mut menus = items.into_iter().filter_map(|item| match item {
            OwnedMenuItem::Submenu(menu) => Some(menu),
            _ => None,
        });
        let menu = menus.find(|menu| menu.name == *name);
        items = menu.with_context(|| format!("no menu {name}"))?.items;
    }
    Ok(items)
}

/// What macOS reports for a key, which may be written after `shift-` or `alt-`.
fn keystroke(key: &str) -> anyhow::Result<Keystroke> {
    let (shift, alt, name) = match key.split_once('-') {
        Some(("shift", name)) => (true, false, name),
        Some(("alt", name)) => (false, true, name),
        _ => (false, false, key),
    };
    let (name, _) = KEYMAP
        .iter()
        .find(|(bound, _)| *bound == name)
        .with_context(|| format!("{key:?} is not bound to anything; `dj map` lists the keys"))?;
    let symbol = match *name {
        "1" => Some("!"),
        "2" => Some("@"),
        "3" => Some("#"),
        "4" => Some("$"),
        "5" => Some("%"),
        "6" => Some("^"),
        "7" => Some("&"),
        _ => None,
    };
    let mut stroke = Keystroke::parse(symbol.filter(|_| shift).unwrap_or(name))?;
    stroke.modifiers.shift = shift && symbol.is_none();
    stroke.modifiers.alt = alt;
    Ok(stroke)
}
