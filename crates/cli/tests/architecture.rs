use std::{collections::BTreeSet, fs, path::Path};

/// What each crate may depend on. Widening a line here is a design decision.
const ALLOWED: [(&str, &[&str]); 8] = [
    ("engine", &["libm"]),
    ("analysis", &["anyhow", "engine", "symphonia"]),
    ("library", &["analysis", "anyhow", "engine", "rusqlite"]),
    (
        "host",
        &["anyhow", "cpal", "engine", "rtrb", "serde", "triple_buffer"],
    ),
    ("settings", &["anyhow", "serde", "toml"]),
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
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut paths = ALLOWED
        .map(|(name, _)| crates.join(name).join("src"))
        .to_vec();
    while let Some(path) = paths.pop() {
        if path.is_dir() {
            paths.extend(fs::read_dir(path).unwrap().map(|file| file.unwrap().path()));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let source = fs::read_to_string(&path).unwrap();
            assert!(!source.contains("#[test]"), "{} has tests", path.display());
        }
    }
}
