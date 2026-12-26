use app::{Assets, DjView, Parts, SMALLEST_WINDOW, TRAFFIC_LIGHTS, USUAL_WINDOW};
use gpui::{
    App, AppContext as _, AsyncApp, Bounds, CursorHideMode, TitlebarOptions, WindowAppearance,
    WindowBounds, WindowHandle, WindowOptions,
};
use host::Speakers;
use library::Library;
use std::{
    cell::RefCell,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::Arc,
};

/// Until a device is opened, which then sets its own.
const STARTING_SAMPLE_RATE: f64 = 48_000.0;

/// Files opened from the Finder, which may be before there is a window to open them in.
#[derive(Default)]
struct Opened {
    waiting: Vec<PathBuf>,
    window: Option<(AsyncApp, WindowHandle<DjView>)>,
}

impl Opened {
    fn open(&mut self) {
        let Some((cx, window)) = self.window.clone() else {
            return;
        };
        let paths = std::mem::take(&mut self.waiting);
        if paths.is_empty() {
            return;
        }
        cx.spawn(async move |cx| {
            window
                .update(cx, |view, _, cx| view.open_paths(&paths, None, cx))
                .ok();
        })
        .detach();
    }
}

fn main() {
    let opened = Rc::new(RefCell::new(Opened::default()));
    let application = gpui_platform::application().with_assets(Assets);
    application.on_open_urls({
        let opened = opened.clone();
        move |urls| {
            let mut opened = opened.borrow_mut();
            opened
                .waiting
                .extend(urls.iter().filter_map(|url| path_of(url)));
            opened.open();
        }
    });
    application.run(|cx: &mut App| {
        if let Err(error) = start(opened, cx) {
            eprintln!("open-dj could not start: {error:#}");
            cx.quit();
        }
    });
}

/// The file at a `file://` address, in which some bytes are written as `%` and two digits.
fn path_of(url: &str) -> Option<PathBuf> {
    let mut parts = url.strip_prefix("file://")?.split('%');
    let mut path = parts.next()?.as_bytes().to_vec();
    for part in parts {
        path.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        path.extend(&part.as_bytes()[2..]);
    }
    Some(String::from_utf8(path).ok()?.into())
}

fn start(opened: Rc<RefCell<Opened>>, cx: &mut App) -> anyhow::Result<()> {
    let home = env::home_dir().ok_or_else(|| anyhow::anyhow!("no home directory"))?;
    let settings = home.join(".config/open-dj/settings.toml");
    app::init(settings, Box::new(edit), cx)?;
    // Keys are held while the trackpad moves, and hiding the pointer at each repeat makes it flicker.
    cx.set_cursor_hide_mode(CursorHideMode::Never);
    cx.set_window_appearance(Some(WindowAppearance::Dark));
    cx.on_window_closed(|cx, _| cx.quit()).detach();

    let support = home.join("Library/Application Support/Open DJ");
    let state_path = support.join("state.json");
    // Its name before the user had settings of their own.
    fs::rename(support.join("settings.json"), &state_path).ok();
    let (remote, renderer) = host::link(STARTING_SAMPLE_RATE);
    let parts = Parts {
        remote,
        audio: Arc::new(Speakers::new(renderer)),
        library: Library::open(&support.join("library.db"))?,
        state_path,
    };

    let screen = cx.primary_display().map(|display| display.bounds().size);
    let screen = screen.unwrap_or(USUAL_WINDOW);
    let bounds = Bounds::centered(None, USUAL_WINDOW.min(&screen), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(SMALLEST_WINDOW),
        titlebar: Some(TitlebarOptions {
            title: Some("Open DJ".into()),
            appears_transparent: true,
            traffic_light_position: Some(TRAFFIC_LIGHTS),
        }),
        app_owns_titlebar_drag: true,
        // Music goes on, and is watched, while another app is in front.
        inactive_frame_interval: None,
        ..Default::default()
    };
    let window = cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            let mut view = DjView::new(parts, window, cx);
            for path in env::args_os().skip(1).map(PathBuf::from) {
                match library::is_mix(&path) {
                    true => view.open_mix(path, cx),
                    false => view.open_folder(path, cx),
                }
            }
            follow_reduced_motion(cx);
            cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    follow_reduced_motion(cx);
                }
            })
            .detach();
            view
        })
    });
    cx.spawn(async move |cx| match window.await {
        Ok(window) => {
            let mut opened = opened.borrow_mut();
            opened.window = Some((cx.clone(), window));
            opened.open();
        }
        Err(error) => {
            eprintln!("open-dj could not open its window: {error:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.activate(true);
    Ok(())
}

/// In their text editor, as few apps claim such a file for their own.
fn edit(file: &Path, cx: &App) {
    let mut open = Command::new("/usr/bin/open");
    open.arg("-t").arg(file);
    cx.background_spawn(async move {
        if !open.status().is_ok_and(|status| status.success()) {
            eprintln!("open-dj could not open a text editor");
        }
    })
    .detach();
}

/// Moves less if the user has asked the system for that. GPUI does not look.
fn follow_reduced_motion(cx: &mut App) {
    let read = cx.background_spawn(async {
        let mut defaults = Command::new("/usr/bin/defaults");
        let setting = defaults.args(["read", "com.apple.universalaccess", "reduceMotion"]);
        setting
            .output()
            .is_ok_and(|output| output.stdout.starts_with(b"1"))
    });
    cx.spawn(async move |cx| {
        let is_reduced = read.await;
        cx.update(|cx| cx.set_reduce_motion(is_reduced));
    })
    .detach();
}
