use app::DjView;
use gpui::{App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use host::Device;
use library::Library;
use std::{env, path::PathBuf};

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        if let Err(error) = start(cx) {
            eprintln!("open-dj could not start: {error:#}");
            cx.quit();
        }
    });
}

fn start(cx: &mut App) -> anyhow::Result<()> {
    app::load_fonts(cx)?;
    let home = env::home_dir().ok_or_else(|| anyhow::anyhow!("no home directory"))?;
    let library = Library::open(&home.join("Library/Application Support/Open DJ/library.db"))?;
    let (device, remote, problem) = match Device::open(|error| eprintln!("audio: {error}")) {
        Ok((device, remote)) => (Some(device), remote, None),
        Err(error) => (None, host::link(48_000.0).0, Some(error)),
    };

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1280.0), px(800.0)),
            cx,
        ))),
        window_min_size: Some(app::SMALLEST_WINDOW),
        titlebar: Some(TitlebarOptions {
            title: Some("Open DJ".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let window = cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            let mut view = DjView::new(remote, library, window, cx);
            if let Some(problem) = problem {
                view.report(problem, cx);
            }
            if let Some(folder) = env::args_os().nth(1) {
                view.open_folder(PathBuf::from(folder), cx);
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
    cx.on_window_closed(move |cx, _| {
        let _playing = &device;
        cx.quit();
    })
    .detach();
    cx.activate(true);
    Ok(())
}
