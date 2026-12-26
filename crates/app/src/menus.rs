//! Where the actions are in the menu bar, and their shortcuts.

use crate::actions::{
    About, Close, FullScreen, Hide, HideOthers, Minimize, OpenFolder, OpenMix, OpenSettings,
    PerformMix, Quit, ShowAll, Zoom,
};
use gpui::{App, KeyBinding, Menu, MenuItem, SystemMenuType};
use library::MixFile;

pub(crate) fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-o", OpenFolder, None),
        KeyBinding::new("shift-cmd-o", OpenMix, None),
        KeyBinding::new("cmd-w", Close, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
    ]);
    show(Vec::new(), cx);
}

/// Shows the menus, with these mixes to choose from.
pub(crate) fn show(mixes: Vec<MixFile>, cx: &App) {
    let has_none = mixes.is_empty();
    let mixes = mixes
        .into_iter()
        .map(|MixFile { name, path }| MenuItem::action(name, PerformMix { path }));
    cx.set_menus([
        Menu::new("Open DJ").items([
            MenuItem::action("About Open DJ", About),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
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
            MenuItem::submenu(Menu::new("Mixes").items(mixes).disabled(has_none)),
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
