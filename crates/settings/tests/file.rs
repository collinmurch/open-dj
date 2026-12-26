use settings::{Settings, TEMPLATE, create};
use std::{env, fs, path::Path};

#[test]
fn a_new_file_says_what_the_defaults_are() {
    let folder = env::temp_dir().join(format!("open-dj-settings-{}", std::process::id()));
    let path = folder.join("deep/er/settings.toml");
    create(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), TEMPLATE);
    assert_eq!(Settings::read(&path).unwrap(), Settings::default());

    // What the user has written is never written over.
    fs::write(&path, "version = 1\nlibrary.folder = '/here'").unwrap();
    create(&path).unwrap();
    let settings = Settings::read(&path).unwrap();
    assert_eq!(&*settings.library.folder, Path::new("/here"));
    fs::remove_dir_all(folder).unwrap();
}

/// Otherwise, what the file suggests would be a mistake.
#[test]
fn what_a_new_file_suggests_can_be_used() {
    let lines = TEMPLATE.lines().map(|line| match line.strip_prefix("# ") {
        Some(setting) if setting.contains(" = ") => setting,
        _ => line,
    });
    let text = lines.collect::<Vec<_>>().join("\n");
    let settings = Settings::parse(&text).unwrap();
    let home = env::home_dir().unwrap();
    assert_eq!(settings.mixes_folder(), home.join("Music/Mixes"));
}

#[test]
fn what_is_not_set_has_its_default() {
    let home = env::home_dir().unwrap();
    for text in ["", "version = 1", "[library]\n[mixes]"] {
        let settings = Settings::parse(text).unwrap();
        assert_eq!(settings, Settings::default());
        assert_eq!(&*settings.library.folder, home.join("Music"));
        assert_eq!(settings.mixes.lead_in_seconds, 5);
    }
}

#[test]
fn mixes_are_among_the_music_unless_they_have_a_folder() {
    let music = "library.folder = '/music'";
    let settings = Settings::parse(music).unwrap();
    assert_eq!(settings.mixes_folder(), Path::new("/music"));
    let settings = Settings::parse(&format!("{music}\nmixes.folder = '/mixes'")).unwrap();
    assert_eq!(settings.mixes_folder(), Path::new("/mixes"));
}

#[test]
fn a_mistake_says_where_it_is() {
    let mistakes = [
        (
            "[library]\nfoldr = '/music'",
            "line 2: unknown field `foldr`",
        ),
        ("[libary]", "line 1: unknown field `libary`"),
        ("[library]\n\nfolder = 3", "line 3: invalid type"),
        (
            "library.folder = 'music'",
            "line 1: \"music\" does not start with",
        ),
        (
            "mixes.folder = '~someone'",
            "line 1: \"~someone\" does not start",
        ),
        ("[library]\nfolder = '/music", "line 2: "),
        ("[mixes]\nlead_in_seconds = -1", "line 2: invalid value"),
        ("[mixes]\nlead_in_seconds = '5'", "line 2: invalid type"),
        // Whatever else is in it, which this version cannot know.
        ("version = 2\n[lights]", "version 2 is not one"),
        ("version = 0", "version 0 is not one"),
    ];
    for (text, expected) in mistakes {
        let error = format!("{:#}", Settings::parse(text).expect_err(text));
        assert!(error.contains(expected), "{text}: {error}");
        assert!(!error.contains('\n'), "{error}");
    }
}
