use app::{Control, KEYMAP, KeyAction};
use cli::{Options, Script, fuzz};
use std::{fs, path::Path, path::PathBuf, thread};

fn options(name: &str) -> Options {
    let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    Options { output, gpu: false }
}

fn scripts() -> Vec<(PathBuf, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts");
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "dj"))
        .map(|path| (path.clone(), fs::read_to_string(path).unwrap()))
        .collect()
}

#[test]
fn every_script_passes_and_looks_as_approved() {
    thread::scope(|scope| {
        for (path, source) in scripts() {
            scope.spawn(move || {
                let name = path.file_stem().unwrap().to_string_lossy();
                let golden = path.with_extension("golden");
                Script::new(options(&name), Some((golden, false)))
                    .and_then(|mut script| script.run(&path.to_string_lossy(), &source))
                    .unwrap_or_else(|error| panic!("{error:?}"));
            });
        }
    });
}

#[test]
fn every_control_and_key_appears_in_a_script() {
    let sources = scripts().into_iter().map(|(_, source)| source);
    let lines = sources.collect::<Vec<_>>().join("\n");
    let uses = |verbs: [&str; 2], name: &str| {
        lines.lines().any(|line| {
            let mut words = line.split_whitespace();
            words.next().is_some_and(|verb| verbs.contains(&verb)) && words.next() == Some(name)
        })
    };
    let controls = Control::all()
        .map(|control| control.to_string())
        .filter(|name| !uses(["click", "drag"], name));
    // The system's file dialog cannot open without a window.
    let keys = KEYMAP
        .iter()
        .filter(|(_, action)| *action != KeyAction::OpenFolder)
        .map(|(key, _)| (*key).to_owned())
        .filter(|key| !uses(["key", "hold"], key));
    assert_eq!(controls.chain(keys).collect::<Vec<_>>(), [""; 0]);
}

#[test]
fn random_use_breaks_nothing() {
    thread::scope(|scope| {
        for seed in 1..=4 {
            scope.spawn(move || {
                fuzz(options(&format!("fuzz-{seed}")), seed, 150)
                    .unwrap_or_else(|error| panic!("{error:?}"));
            });
        }
    });
}

#[test]
fn a_wrong_expectation_fails_and_leaves_evidence() {
    let options = options("wrong");
    let evidence = options.output.join("failure.png");
    let mut script = Script::new(options, None).unwrap();
    let error = script.run("wrong", "key w\nexpect a.playing == true");
    let message = format!("{:#}", error.unwrap_err());
    assert!(message.contains("wrong:2"), "{message}");
    assert!(message.contains("a.playing is false"), "{message}");
    assert!(evidence.exists());
    for mistake in [
        "expect a.plying == true",
        "key y",
        "click a.lod",
        "drag a.play 1",
        "jump",
    ] {
        assert!(script.line(mistake).is_err(), "{mistake} was accepted");
    }
}

#[test]
fn a_changed_screen_fails_against_its_golden() {
    let options = options("changed");
    let golden = options.output.join("golden");
    let mut bless = Script::new(options.clone(), Some((golden.clone(), true))).unwrap();
    bless.line("shot screen").unwrap();
    let mut script = Script::new(options, Some((golden, false))).unwrap();
    script.line("shot screen").unwrap();
    script.line("drag a.fader 0.9").unwrap();
    assert!(script.line("shot screen").is_err());
}
