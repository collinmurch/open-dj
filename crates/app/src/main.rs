use app::{Assets, DjView, OpenFolder, OpenMix, Parts, SMALLEST_WINDOW, USUAL_WINDOW};
use gpui::{
    App, AppContext as _, Bounds, CursorHideMode, KeyBinding, Menu, MenuItem, TitlebarOptions,
    WindowBounds, WindowOptions, actions,
};
use host::Speakers;
use library::Library;
use std::{env, path::PathBuf, sync::Arc};

actions!(open_dj, [Quit]);

/// Until a device is opened, which then sets its own.
const STARTING_SAMPLE_RATE: f64 = 48_000.0;

fn main() {
    let application = gpui_platform::application().with_assets(Assets);
    application.run(|cx: &mut App| {
        if let Err(error) = start(cx) {
            eprintln!("open-dj could not start: {error:#}");
            cx.quit();
        }
    });
}

fn start(cx: &mut App) -> anyhow::Result<()> {
    app::load_fonts(cx)?;
    // Keys are held while the trackpad moves, and hiding the pointer at each repeat makes it flicker.
    cx.set_cursor_hide_mode(CursorHideMode::Never);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-o", OpenFolder, None),
        KeyBinding::new("cmd-m", OpenMix, None),
    ]);
    cx.set_menus([
        Menu::new("Open DJ").items([MenuItem::action("Quit Open DJ", Quit)]),
        Menu::new("File").items([
            MenuItem::action("Open Folder…", OpenFolder),
            MenuItem::action("Perform Mix…", OpenMix),
        ]),
    ]);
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
            ..Default::default()
        }),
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
            view
        })
    });
    cx.spawn(async move |cx| {
        if let Err(error) = window.await {
            eprintln!("open-dj could not open its window: {error:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.activate(true);
    Ok(())
}
