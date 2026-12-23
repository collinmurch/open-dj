use app::{Control, KEYMAP, Mix};
use cli::{Script, fuzz, run_all};
use std::{fs, path::Path, path::PathBuf, thread};

fn output(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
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
    let paths = scripts().into_iter().map(|(path, _)| path);
    run_all(&paths.collect::<Vec<_>>(), &output(""), Some(false))
        .unwrap_or_else(|error| panic!("{error:?}"));
}

/// With made up songs, as real ones cannot be kept here. They have the right titles, and last longer.
#[test]
fn every_mix_can_be_performed() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mixes");
    let mixes = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    thread::scope(|scope| {
        for path in mixes {
            scope.spawn(move || perform(&path).unwrap_or_else(|error| panic!("{error:?}")));
        }
    });
}

fn perform(path: &Path) -> anyhow::Result<()> {
    let mix = Mix::parse(&fs::read_to_string(path)?)?;
    let songs = mix.titles().zip([129, 126, 125].into_iter().cycle());
    let songs = songs.map(|(title, bpm)| format!(" {}:{bpm}:400", title.replace(' ', "_")));
    let name = path.file_stem().unwrap().to_string_lossy();
    let mut script = Script::new(output(&format!("mix-{name}")), None)?;
    script.line(&format!("library{}", songs.collect::<String>()))?;
    script.line(&format!("perform {}", path.display()))?;
    // Until the first song is read, there is nothing to hear.
    script.line("wait 1")?;
    script.session_mut().finish_performing(true)?;
    // Less than a beat, as a last fade ends in a moment of silence.
    script.line("expect main.gap_ms < 100")
}

#[test]
fn a_mistake_in_a_mix_is_found_before_it_starts() {
    let mistakes = [
        ("load one Song\none.lwo off", "a.lwo"),
        ("one.low off", "no track called one"),
        ("load one Song\nload one Other", "called one too"),
        (
            "load one Song\nload two Other\nload three Third\none.low off",
            "no track called one",
        ),
        ("load one Song\none.low 3", "cannot be set to 3"),
        ("load one Song\none.low -99db", "cannot be set to -99db"),
        ("load one Song\none.play on over 3 beats", "changes at once"),
        ("load one Song\none.fader off for 3 beats", "`over`"),
        ("wait 3 blinks", "blinks"),
        ("wait until one 0:30", "no track called one"),
        ("click a.play", "click"),
    ];
    for (text, expected) in mistakes {
        let error = Mix::parse(text).expect_err(text);
        let message = format!("{error:#}");
        assert!(message.contains(expected), "{text}: {message}");
        let last = format!("line {}:", text.lines().count());
        assert!(message.contains(&last), "{text}: {message}");
    }
}

#[test]
fn every_control_and_key_appears_in_a_script() {
    let sources = scripts().into_iter().map(|(_, source)| source);
    let lines = sources.collect::<Vec<_>>().join("\n");
    let uses = |verbs: &[&str], name: &str| {
        lines.lines().any(|line| {
            let mut words = line.split_whitespace();
            words.next().is_some_and(|verb| verbs.contains(&verb)) && words.next() == Some(name)
        })
    };
    let controls = Control::all()
        .map(|control| control.to_string())
        .filter(|name| !uses(&["click", "drag", "grab", "hover"], name));
    let keys = KEYMAP
        .iter()
        .map(|(key, _)| (*key).to_owned())
        .filter(|key| !uses(&["key", "hold", "press"], key));
    assert_eq!(controls.chain(keys).collect::<Vec<_>>(), [""; 0]);
}

#[test]
fn random_use_breaks_nothing() {
    thread::scope(|scope| {
        for seed in 1..=4 {
            scope.spawn(move || {
                fuzz(output(&format!("fuzz-{seed}")), seed, 150)
                    .unwrap_or_else(|error| panic!("{error:?}"));
            });
        }
    });
}

#[test]
fn a_wrong_expectation_fails_and_leaves_evidence() {
    let output = output("wrong");
    let evidence = output.join("failure.png");
    let mut script = Script::new(output, None).unwrap();
    let error = script.run("wrong", "key 2\nexpect a.play == true");
    let message = format!("{:#}", error.unwrap_err());
    assert!(message.contains("wrong:2"), "{message}");
    assert!(message.contains("a.play is false"), "{message}");
    assert!(evidence.exists());
    for mistake in [
        "expect a.plya == true",
        "key j",
        "click a.lod",
        "drag a.play 1",
        "jump",
    ] {
        assert!(script.line(mistake).is_err(), "{mistake} was accepted");
    }
}

#[test]
fn a_changed_screen_fails_against_its_golden() {
    let golden = output("changed-golden");
    let mut bless = Script::new(output("changed"), Some((golden.clone(), true))).unwrap();
    bless.line("shot screen").unwrap();
    let mut script = Script::new(output("changed"), Some((golden, false))).unwrap();
    script.line("shot screen").unwrap();
    script.line("drag a.fader 0.9").unwrap();
    assert!(script.line("shot screen").is_err());
}
