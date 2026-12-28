//! Everything the app can be told to do by name, however it is asked: from a menu or with a shortcut.
//!
//! What happens is up to whoever has what it takes: the view for the music, and here for the app and
//! its window.

use gpui::{App, PromptLevel, Window, actions};

actions!(
    open_dj,
    [
        About,
        /// Opens the settings file in a text editor.
        OpenSettings,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        /// Asks for a folder of music, and opens it.
        OpenFolder,
        /// Asks for a mix, and loads it.
        OpenMix,
        /// Opens the mix being performed in a text editor.
        EditMix,
        /// Stops the mix being performed, and puts it away.
        EjectMix,
        /// Plays or pauses the mix being performed, or else the decks.
        PlayOrPause,
        ShowMusic,
        ShowMixes,
        Close,
        Minimize,
        Zoom,
        FullScreen
    ]
);

pub(crate) fn init(cx: &mut App) {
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
}

fn in_window(cx: &mut App, act: impl FnOnce(&mut Window, &mut App) + 'static) {
    if let Some(window) = cx.active_window() {
        // Not at once, as the action may have come from the window itself.
        cx.defer(move |cx| {
            window.update(cx, |_, window, cx| act(window, cx)).ok();
        });
    }
}
