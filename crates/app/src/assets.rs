use gpui::{App, AssetSource, SharedString};
use std::borrow::Cow;

/// Everything the interface draws that is not code, built into the program.
pub struct Assets;

macro_rules! icons {
    ($($name:literal),*) => {
        const ICONS: &[(&str, &[u8])] =
            &[$(($name, include_bytes!(concat!("../assets/icons/", $name, ".svg")))),*];
    };
}

icons!(
    "play",
    "pause",
    "load",
    "headphones",
    "speaker",
    "folder",
    "chevron",
    "check"
);

impl AssetSource for Assets {
    fn load(&self, name: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let icon = ICONS.iter().find(|(icon, _)| *icon == name);
        Ok(icon.map(|(_, data)| Cow::Borrowed(*data)))
    }

    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(name, _)| (*name).into()).collect())
    }
}

pub fn load_fonts(cx: &App) -> anyhow::Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Lilex-Regular.ttf")),
    ])
}
