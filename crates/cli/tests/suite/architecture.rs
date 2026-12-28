use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

/// What each crate may depend on. Widening a line here is a design decision.
const ALLOWED: [(&str, &[&str]); 9] = [
    ("engine", &["libm"]),
    ("analysis", &["anyhow", "engine", "symphonia"]),
    ("library", &["analysis", "anyhow", "engine", "rusqlite"]),
    (
        "host",
        &["anyhow", "cpal", "engine", "rtrb", "serde", "triple_buffer"],
    ),
    ("settings", &["anyhow", "serde", "toml"]),
    ("language", &[]),
    ("desktop", &["anyhow"]),
    (
        "app",
        &[
            "analysis",
            "anyhow",
            "desktop",
            "engine",
            "futures-channel",
            "gpui",
            "gpui_platform",
            "host",
            "language",
            "library",
            "serde",
            "serde_json",
            "settings",
        ],
    ),
    (
        "cli",
        &[
            "analysis",
            "anyhow",
            "app",
            "desktop",
            "engine",
            "gpui",
            "gpui_platform",
            "gpui_platform_apple",
            "host",
            "hound",
            "image",
            "language",
            "library",
        ],
    ),
];

#[test]
fn crates_depend_only_on_what_the_design_allows() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let names = |entries: fs::ReadDir| {
        entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| !name.starts_with('.'))
            .collect::<BTreeSet<_>>()
    };
    let expected = ALLOWED.map(|(name, _)| name.to_owned());
    assert_eq!(
        names(fs::read_dir(crates).unwrap()),
        BTreeSet::from(expected)
    );

    for (name, allowed) in ALLOWED {
        let manifest = fs::read_to_string(crates.join(name).join("Cargo.toml")).unwrap();
        let mut in_dependencies = false;
        for line in manifest.lines() {
            if let Some(section) = line.strip_prefix('[') {
                in_dependencies = section == "dependencies]";
                assert!(
                    in_dependencies
                        || section == "dev-dependencies]"
                        || !section.contains("dependencies"),
                    "{name}: [{section} would hide dependencies from this test"
                );
            } else if in_dependencies
                && let Some((dependency, _)) = line.split_once(['.', ' ', '='])
            {
                assert!(
                    allowed.contains(&dependency),
                    "{name} may not depend on {dependency}"
                );
            }
        }
    }
}

/// `make check` would never run them.
#[test]
fn tests_live_in_tests_folders() {
    for (path, source) in sources(&["src"]) {
        assert!(!source.contains("#[test]"), "{path} has tests");
    }
}

/// The modules of each crate, from what stands by itself to what brings it all together. Each may name only
/// what is in those before it. What it asks of the window, as a method of `DjView`, is not seen here.
const LAYERS: [(&str, &[&str]); 9] = [
    (
        "engine",
        &[
            "track command dsp snapshot",
            "tempo channel headphones score",
            "deck sync mixer timeline",
        ],
    ),
    ("analysis", &["decode waveform grid"]),
    ("library", &[]),
    ("host", &["bridge link output speakers"]),
    ("settings", &[]),
    (
        "language",
        &[
            "error package",
            "value tree",
            "structure",
            "grammar names",
            "help read",
            "plan",
            "mix",
        ],
    ),
    ("desktop", &["mac"]),
    (
        "app",
        &[
            "theme actions menus assets settings_store",
            "tabs layout control mixing keys mix",
            "waveform motion",
            "state status pointer hands loops keyboard",
            "widgets sliders popup scroll list panes dragging",
            "outputs deck mixer title_bar sidebar",
            "rehearsal page performance playback notices mix_panel",
            "reading browser mixes",
            "view",
        ],
    ),
    (
        "cli",
        &[
            "desk stage fixture facts e2e expect raster film compare",
            "session script fuzz bench",
        ],
    ),
];

/// What a module may use though it comes later, and, if it `goes_on`, those after that module too.
const EXCEPTIONS: [(&str, &str, bool); 2] = [
    // One that has rehearsed takes over from the one that plays.
    ("command", "Engine", false),
    // Every part of the window adds to it what it does there. Those before know of no window.
    ("state", "DjView", true),
];

#[test]
fn modules_use_only_those_before_them() {
    assert_eq!(LAYERS.map(|(name, _)| name), ALLOWED.map(|(name, _)| name));
    for (name, layers) in LAYERS {
        let order = layers.join(" ");
        let order = order.split(' ').filter(|module| !module.is_empty());
        let order = order.collect::<Vec<_>>();
        let src = format!("{name}/src/");
        let files = sources(&["src"]);
        let files = files.iter().filter_map(|(path, source)| {
            let module = path.strip_prefix(&src)?.split(['/', '.']).next()?;
            Some((module, path, source))
        });
        let files = files.collect::<Vec<_>>();
        for module in &order {
            let exists = files.iter().any(|(other, ..)| other == module);
            assert!(exists, "{name} has no `{module}`: take it out of `LAYERS`");
        }
        let root = files.iter().find(|(module, ..)| *module == "lib");
        let root = root.map_or("", |(.., source)| source.as_str());
        // Which module has what the crate offers under its own name.
        let mut homes = HashMap::new();
        for line in root.split("use ").skip(1) {
            let item = line.split(';').next().unwrap();
            if let Some((module, items)) = item.split_once("::") {
                homes.extend(first_names(items).into_iter().map(|item| (item, module)));
            }
        }
        for (module, path, source) in files {
            if ["lib", "main"].contains(&module) {
                continue;
            }
            let place = order.iter().position(|other| *other == module);
            let place = place.unwrap_or_else(|| panic!("{path}: give it a place in `LAYERS`"));
            assert!(
                !source.contains("super::super::")
                    && (path.matches('/').count() > 2 || !source.contains("super::")),
                "{path}: write `crate::`, so that this test sees what it uses"
            );
            for used in source.split("crate::").skip(1).flat_map(first_names) {
                let excused = |(who, what, goes_on): &(&str, &str, bool)| {
                    let from = order.iter().position(|other| other == who);
                    *what == used
                        && from.is_some_and(|from| from == place || *goes_on && from < place)
                };
                let home = homes.get(used).copied().unwrap_or(used);
                let later = order[place + 1..].contains(&home);
                assert!(
                    !later || EXCEPTIONS.iter().any(excused),
                    "{path}: `{module}` may not use `{used}`, which is built on it. Move what they \
                     share to a module before both, or let the later one call this one"
                );
            }
        }
    }
}

/// The first name of a path, or of each in braces: `a` and `b` of `{a::{c, d}, b}`.
fn first_names(path: &str) -> Vec<&str> {
    let is_name = |character: char| character.is_alphanumeric() || character == '_';
    let first = |path| str::split(path, |character| !is_name(character)).next();
    let Some(inside) = path.strip_prefix('{') else {
        return first(path).into_iter().collect();
    };
    let mut depth = 0;
    let end = inside.find(|character| {
        depth += i32::from(character == '{') - i32::from(character == '}');
        depth < 0
    });
    let mut depth = 0;
    let parts = inside[..end.unwrap()].split(|character| {
        depth += i32::from(character == '{') - i32::from(character == '}');
        depth == 0 && character == ','
    });
    let names = parts.filter_map(|part| first(part.trim()));
    names.filter(|name| !name.is_empty()).collect()
}

/// Clippy cannot tell these from what is asked of `theme.rs`.
#[test]
fn only_the_theme_makes_colours_and_text_sizes() {
    for (path, source) in sources(&["src"]) {
        // It may return one.
        let source = source.replace("-> Hsla {", "");
        let is_told = path.starts_with("app/") && path != "app/src/theme.rs";
        for made in ["Hsla {", "Rgba {", "text_size(px("] {
            assert!(
                !is_told || !source.contains(made),
                "{path}: `{made}`: give it a name in `theme.rs`, by what it is for"
            );
        }
    }
}

/// A part that does one thing is read in one go.
#[test]
fn files_and_structs_are_small() {
    const MOST_LINES: usize = 500;
    const MOST_FIELDS: usize = 24;

    for (path, source) in sources(&["src", "tests"]) {
        let lines = source.lines().count();
        assert!(
            lines <= MOST_LINES,
            "{path} has {lines} lines, of at most {MOST_LINES}. Give a part of it a module of its own"
        );
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            if !line.contains("struct ") || !line.ends_with('{') {
                continue;
            }
            let body = lines.by_ref().take_while(|line| line.trim() != "}");
            // Not the rest of a type that goes over several lines, which is further in.
            let indent = line.len() - line.trim_start().len() + 4;
            let is_field = |line: &&str| {
                let name = line.get(indent..).unwrap_or_default();
                name.starts_with(|first: char| first.is_alphabetic()) && name.contains(':')
            };
            let fields = body.filter(is_field);
            let fields = fields.count();
            assert!(
                fields <= MOST_FIELDS,
                "{path}: `{line}` has {fields} fields, of at most {MOST_FIELDS}. Move those that change \
                 together into the module that changes them, as a struct of its own"
            );
        }
    }
}

/// Every Rust file in these folders of each crate, by its path from `crates`.
fn sources(folders: &[&str]) -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut paths = ALLOWED
        .iter()
        .flat_map(|(name, _)| {
            folders
                .iter()
                .map(move |folder| crates.join(name).join(folder))
        })
        .filter(|path| path.exists())
        .collect::<Vec<PathBuf>>();
    let mut sources = Vec::new();
    while let Some(path) = paths.pop() {
        if path.is_dir() {
            paths.extend(fs::read_dir(path).unwrap().map(|file| file.unwrap().path()));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let name = path.strip_prefix(crates).unwrap().display().to_string();
            sources.push((name, fs::read_to_string(&path).unwrap()));
        }
    }
    sources
}
