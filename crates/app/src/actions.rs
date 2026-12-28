//! Every named action, for menus and shortcuts. The view handles those about music, and this module
//! those about the app and its window.

use engine::DeckId;
use gpui::{Action, App, PromptLevel, Window, actions};
use library::Entry;
use std::path::PathBuf;

actions!(
    open_dj,
    [
        About,
        OpenSettings,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        OpenFolder,
        OpenMix,
        EjectMix,
        /// Plays or pauses the mix, or else the decks.
        PlayOrPause,
        ShowMusic,
        ShowMixes,
        Close,
        Minimize,
        Zoom,
        FullScreen
    ]
);

/// Opens a file in the text editor.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = open_dj, no_json)]
pub(crate) struct EditFile(pub(crate) PathBuf);

/// Shows a file in the Finder.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = open_dj, no_json)]
pub(crate) struct RevealFile(pub(crate) PathBuf);

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = open_dj, no_json)]
pub(crate) struct PlayMix(pub(crate) PathBuf);

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = open_dj, no_json)]
pub(crate) struct LoadTrack(pub(crate) DeckId, pub(crate) Entry);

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
        // Deferred, since the action may have come from the window itself.
        cx.defer(move |cx| {
            window.update(cx, |_, window, cx| act(window, cx)).ok();
        });
    }
}
