mod hands;

use crate::{
    desk::Desk,
    facts::{self, Facts, Heard},
    film::Film,
    fixture::Fixture,
    raster::SoftwareRenderer,
    stage::Stage,
};
use anyhow::{Context as _, bail, ensure};
use app::{Assets, Control, DjView, Line, Parts};
use engine::{Frame, Output};
use gpui::{
    App, AppContext as _, Bounds, Empty, HeadlessAppContext, OwnedMenuItem, Pixels, Point, Size,
    WindowHandle, px, size,
};
use gpui_platform_apple::AppleTextSystem;
use host::{Renderer, link};
use image::RgbaImage;
use language::Value;
use library::Library;
use std::{
    fs,
    path::{self, Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const SAMPLE_RATE: u32 = 48_000;
const FRAMES_PER_SECOND: u32 = 60;
const AUDIO_PER_FRAME: usize = (SAMPLE_RATE / FRAMES_PER_SECOND) as usize;
const WINDOW: Size<Pixels> = size(px(1280.0), px(800.0));
const MUSIC: &str = "music";
const MIXES: &str = "mixes";
const ELSEWHERE: &str = "elsewhere";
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
        let music = output.join(MUSIC);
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
        let folder = self.output.join(MUSIC);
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
        let folder = self.output.join(ELSEWHERE);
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

    /// Makes one that can be edited, and returns where it is.
    pub fn copy_mix(&self, path: &Path) -> anyhow::Result<PathBuf> {
        let folder = self.output.join(MIXES);
        fs::create_dir_all(&folder)?;
        let copy = folder.join(path.file_name().context("a mix has a name")?);
        // One that is missing is for the app to find out.
        if path.exists() {
            fs::copy(path, &copy)?;
        }
        Ok(copy)
    }

    /// Puts other words in the file last opened in the text editor, and saves it there.
    pub fn edit(&mut self, words: &str, others: &str) -> anyhow::Result<()> {
        let file = self.desk.edited();
        let file = file.context("nothing is open in the text editor")?;
        ensure!(
            file.starts_with(&self.output),
            "{} is not a copy",
            file.display()
        );
        let text = fs::read_to_string(&file)?;
        let count = text.matches(words).count();
        ensure!(count == 1, "{words:?} is there {count} times");
        fs::write(&file, text.replace(words, others))?;
        self.desk.tell_of(&file);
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

    /// Performs lines of a mix, letting time pass until they are done. Each is `seen` once it is.
    pub fn perform(
        &mut self,
        lines: &[Line],
        seen: impl Fn(&Self, &Line) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        ensure!(
            !self.read(DjView::is_performing)?,
            "a mix is being performed, which this would end"
        );
        self.window.update(&mut self.cx, |view, _, cx| {
            view.perform(lines.to_vec(), cx);
        })?;
        let mut done = 0;
        self.go_on(false, |session| {
            let performed = session.read(DjView::performed)?.unwrap_or(lines.len());
            let new = lines.get(done..performed).unwrap_or_default();
            done = performed;
            new.iter().try_for_each(|line| seen(session, line))
        })
    }

    /// Lets time pass until nothing is left to perform. `unseen`, nothing is drawn meanwhile, as when
    /// the window is hidden: the sound is the same, and sooner ready.
    pub fn finish_performing(&mut self, unseen: bool) -> anyhow::Result<()> {
        self.go_on(unseen, |_| Ok(()))
    }

    fn go_on(
        &mut self,
        unseen: bool,
        mut watch: impl FnMut(&Self) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        /// Nothing changing for this long, it is waiting for what will not come.
        const STUCK_SECONDS: u32 = 30;
        self.recent = self.main.len();
        let mut quiet = 0;
        loop {
            let is_performing = self.read(DjView::is_performing)?;
            if !is_performing && let Some(problem) = self.read(|view| view.problem())? {
                bail!("{problem}");
            }
            watch(self)?;
            if !is_performing {
                return Ok(());
            }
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

    /// How long something takes, by the beat of the music if it is in beats.
    pub fn seconds(&self, long: &Value) -> anyhow::Result<f64> {
        match long {
            Value::Seconds(seconds) => Ok(*seconds),
            Value::Length(beats) => Ok(beats * self.read(|view| view.snapshot().beat)?),
            _ => bail!("{long} is not a length"),
        }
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
        let playing = self.desk.playing();
        let state = playing.as_ref().map(|playing| match playing.is_paused {
            true => "paused",
            false => "playing",
        });
        let title = playing.as_ref().map(|playing| playing.title.as_str());
        let about = [
            ("edited file", edited),
            ("media state", state),
            ("media title", title),
        ];
        for (name, text) in about {
            if let Some(text) = text {
                facts.insert(name.into(), facts::text(text));
            }
        }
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

    /// Deletes the tracks that were made up for it, which take far more room than all else that it leaves.
    pub fn delete_tracks(&self) -> anyhow::Result<()> {
        for folder in [MUSIC, ELSEWHERE].map(|name| self.output.join(name)) {
            if folder.exists() {
                fs::remove_dir_all(folder)?;
            }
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
