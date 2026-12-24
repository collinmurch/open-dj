use app::{
    Assets, DjView, OpenFolder, OpenMix, Parts, SMALLEST_WINDOW, TRAFFIC_LIGHTS, USUAL_WINDOW,
};
use gpui::{
    App, AppContext as _, AsyncApp, Bounds, CursorHideMode, KeyBinding, Menu, MenuItem,
    PromptLevel, SystemMenuType, TitlebarOptions, Window, WindowAppearance, WindowBounds,
    WindowHandle, WindowOptions, actions,
};
use host::Speakers;
use library::Library;
use std::{cell::RefCell, env, path::PathBuf, process::Command, rc::Rc, sync::Arc};

actions!(
    open_dj,
    [
        About, Hide, HideOthers, ShowAll, Quit, Close, Minimize, Zoom, FullScreen
    ]
);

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
    app::load_fonts(cx)?;
    // Keys are held while the trackpad moves, and hiding the pointer at each repeat makes it flicker.
    cx.set_cursor_hide_mode(CursorHideMode::Never);
    cx.set_window_appearance(Some(WindowAppearance::Dark));
    set_menus(cx);
    cx.on_window_closed(|cx, _| cx.quit()).detach();

    let home = env::home_dir().ok_or_else(|| anyhow::anyhow!("no home directory"))?;
    let support = home.join("Library/Application Support/Open DJ");
    let (remote, renderer) = host::link(STARTING_SAMPLE_RATE);
    let parts = Parts {
        remote,
        audio: Arc::new(Speakers::new(renderer)),
        library: Library::open(&support.join("library.db"))?,
        settings_path: support.join("settings.json"),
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
            if let Some(folder) = env::args_os().nth(1) {
                view.open_folder(PathBuf::from(folder), cx);
            }
            if let Some(mix) = env::args_os().nth(2) {
                view.open_mix(PathBuf::from(mix), cx);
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

fn set_menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Close, cx| in_window(cx, |window, _| window.remove_window()));
    cx.on_action(|_: &Minimize, cx| in_window(cx, |window, _| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| in_window(cx, |window, _| window.zoom_window()));
    cx.on_action(|_: &FullScreen, cx| in_window(cx, |window, _| window.toggle_fullscreen()));
    cx.on_action(|_: &About, cx| {
        in_window(cx, |window, cx| {
            let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
            let level = PromptLevel::Info;
            drop(window.prompt(level, "Open DJ", Some(&version), &["OK"], cx));
        });
    });
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-o", OpenFolder, None),
        KeyBinding::new("shift-cmd-o", OpenMix, None),
        KeyBinding::new("cmd-w", Close, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
    ]);
    cx.set_menus([
        Menu::new("Open DJ").items([
            MenuItem::action("About Open DJ", About),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Open DJ", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Open DJ", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("Open Folder…", OpenFolder),
            MenuItem::action("Perform Mix…", OpenMix),
            MenuItem::separator(),
            MenuItem::action("Close", Close),
        ]),
        // The system knows this one by its name, and adds to it.
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::separator(),
            MenuItem::action("Enter Full Screen", FullScreen),
        ]),
    ]);
}

fn in_window(cx: &mut App, act: impl FnOnce(&mut Window, &mut App) + 'static) {
    if let Some(window) = cx.active_window() {
        // Not at once, as the action may have come from the window itself.
        cx.defer(move |cx| {
            window.update(cx, |_, window, cx| act(window, cx)).ok();
        });
    }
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
