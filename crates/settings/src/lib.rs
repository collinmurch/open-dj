//! What the user has chosen, in a file that is theirs to edit.
//!
//! Each part of the app has a section. To add a setting, add its field here with its default, and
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

/// Goes up when a file written before would be misread. That is when to read older ones otherwise.
const VERSION: u32 = 1;

/// What a new file says: every setting there is, at its default.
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
    /// How long before a line of a mix to go to, when it is clicked.
    pub lead_in_seconds: u32,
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
            lead_in_seconds: 5,
        }
    }
}

impl Settings {
    /// Fails if any of it is not understood, and says where.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        #[derive(Deserialize)]
        struct Versioned {
            version: Option<u32>,
        }

        // Before anything else, as another version may have other settings.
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

    /// Where to look for mixes.
    pub fn mixes_folder(&self) -> &Path {
        self.mixes.folder.as_ref().unwrap_or(&self.library.folder)
    }
}

/// Makes a file for the user to edit, unless there is one.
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

/// A folder, written in full or from `~`.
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
