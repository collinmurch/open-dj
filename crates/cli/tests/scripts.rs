use app::{Act, Control, KEYMAP, Mix};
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
    let titles = mix.lines.iter().filter_map(|line| match &line.act {
        Act::Load(_, title) => Some(title),
        Act::Step(_) => None,
    });
    let songs = titles.zip([129, 126, 125].into_iter().cycle());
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
    let one = "prepare one Song on deck a\n";
    let mistakes = [
        ("one.lwo to off", "a track has no lwo, only play"),
        ("two.low to off", "no track called two"),
        ("prepare one Other on deck b", "called one too"),
        ("prepare two Other", "on deck a"),
        ("prepare two Other on deck c", "the decks are a and b"),
        ("prepare b Other on deck b", "cannot be a name"),
        (
            "prepare two \"Other #2\" on deck c",
            "the decks are a and b",
        ),
        ("one.low to 3", "one.low to -6db"),
        ("one.low to -99db", "cannot go to -99db"),
        ("one.low -6db", "needs `to`"),
        ("one.fader to flat", "to 80% over 2 bars, or off, or full"),
        ("one.key to +5 over 1 bar", "at once"),
        ("one.key to 2.5", "one.key to +5"),
        ("one.bpm to nan", "not a tempo"),
        ("one.bpm to 1000", "not a tempo"),
        ("one.play on over 3 beats", "one.play on, or off"),
        ("one.fader to off for 3 beats", "`over`"),
        ("one.loop 4", "one.loop 4 beats"),
        ("one.loop 100 bars", "16 bars"),
        ("one.cue at 2:-5", "not a place"),
        ("after 3 blinks", "blinks"),
        ("after 3", "8 bars"),
        ("at two 0:30", "no track called two"),
        ("every 2 bars", "every 2 bars, 8 times"),
        ("every 2 seconds, 3 times", "every 2 bars, 8 times"),
        (
            "every 2 bars, 3 times\n  every 1 bar, 3 times",
            "longer than",
        ),
        ("every 2 beats, 3 times\n  after 1 bar", "longer than"),
        (
            "one.play on\nevery 2 bars, 3 times\n  at one 0:30",
            "only wait for bars",
        ),
        ("click a.play", "a line starts with prepare"),
        ("low to off", "a line starts with prepare"),
        ("  lwo to off", "a track has no lwo"),
        // What can be read, but would go wrong.
        ("one.jump to 1:00", "`cue at`"),
        ("one.play on\none.cue at 1:00", "`jump to`"),
        ("one.play on\nprepare two Other on deck a", "still playing"),
        ("at one 0:30", "not playing"),
        ("one.play on\none.loop 1 bar\nat one 0:30", "going round"),
        ("one.loop 1 bar\none.roll off", "no roll"),
        (
            "one.low to off over 2 bars\nafter 1 bar\none.low to flat",
            "still on its way, from line 2",
        ),
    ];
    for (text, expected) in mistakes {
        let text = format!("{one}{text}");
        let error = Mix::parse(&text).expect_err(&text);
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
