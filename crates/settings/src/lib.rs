//! The user's settings, from a file that they edit.
//!
//! Each part of the app has a section. To add a setting, add a field here with its default, and
//! describe it in `template.toml`.

use anyhow::{Context as _, anyhow, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    env,
    fs::{self, File},
    io::{ErrorKind, Write as _},
    ops::Deref,
    path::{Path, PathBuf},
};

/// Raise only when an older file would be misread, and handle older versions then.
const VERSION: u32 = 1;

/// A new settings file: every setting, at its default.
pub const TEMPLATE: &str = include_str!("template.toml");

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub version: u32,
    pub library: Library,
    pub mixes: Mixes,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Library {
    pub folder: Folder,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mixes {
    pub folder: Option<Folder>,
    /// How many seconds before a clicked line of a mix to start.
    pub lead_time: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            library: Library::default(),
            mixes: Mixes::default(),
        }
    }
}

impl Default for Library {
    fn default() -> Self {
        let home = env::home_dir().unwrap_or_default();
        Self {
            folder: Folder(home.join("Music")),
        }
    }
}

impl Default for Mixes {
    fn default() -> Self {
        Self {
            folder: None,
            lead_time: 5,
        }
    }
}

impl Settings {
    /// Fails on anything it does not understand, saying where.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        #[derive(Deserialize)]
        struct Versioned {
            version: Option<u32>,
        }

        // Checked first, since another version may have other settings.
        let version = from_toml::<Versioned>(text)?.version.unwrap_or(VERSION);
        ensure!(
            version == VERSION,
            "version {version} is not one that this Open DJ knows, which is {VERSION}"
        );
        from_toml(text)
    }

    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let text = fs::read_to_string(path).with_context(|| name.clone().into_owned())?;
        Self::parse(&text).with_context(|| name.into_owned())
    }

    pub fn mixes_folder(&self) -> &Path {
        self.mixes.folder.as_ref().unwrap_or(&self.library.folder)
    }
}

/// Creates a settings file, unless there is one.
pub fn create(path: &Path) -> anyhow::Result<()> {
    let make = || {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        match File::create_new(path) {
            Ok(mut file) => file.write_all(TEMPLATE.as_bytes()),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error),
        }
    };
    make().with_context(|| format!("making {}", path.display()))
}

/// A full path, or one from `~`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "String")]
pub struct Folder(PathBuf);

impl TryFrom<String> for Folder {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let path = match Path::new(&text).strip_prefix("~") {
            Ok(rest) => env::home_dir().ok_or("no home directory")?.join(rest),
            Err(_) => PathBuf::from(&text),
        };
        match path.is_absolute() {
            true => Ok(Self(path)),
            false => Err(format!("{text:?} does not start with / or ~/")),
        }
    }
}

impl Deref for Folder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

fn from_toml<T: DeserializeOwned>(text: &str) -> anyhow::Result<T> {
    toml::from_str(text).map_err(|error| {
        let message = error.message().replace('\n', ", ");
        match error.span() {
            Some(span) => {
                let line = text[..span.start].matches('\n').count() + 1;
                anyhow!("line {line}: {message}")
            }
            None => anyhow!(message),
        }
    })
}
