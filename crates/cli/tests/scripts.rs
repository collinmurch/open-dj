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
    let one = "prepare one \"Song\" on deck a\n";
    let mistakes = [
        ("prepare one \"Other\" on deck b", "called one too"),
        ("prepare two \"Other\"", "on deck a"),
        (
            "prepare two Other on deck b",
            "prepare future \"Future Avenue\"",
        ),
        ("prepare two \"Other\" on deck c", "the decks are a and b"),
        ("prepare b \"Other\" on deck b", "cannot be a name"),
        (
            "prepare two \"Other #2\" on deck c",
            "the decks are a and b",
        ),
        ("  lwo to off", "a track has no lwo"),
        ("  low snap to off", "nothing else"),
        ("  low to off over 1 bar", "nothing else"),
        ("  play on", "play is a move"),
        ("  cue at 2:-5", "not a place"),
        ("  sync to two", "no track called two"),
        ("section Loud", "such as: section \"Trade"),
        ("one.play on", "is indented under the moment"),
        ("low to off", "is indented under the moment"),
        (
            "after 2 bars",
            "starts with section, prepare, at, then or every",
        ),
        ("click a.play", "a line at the left starts with"),
        ("at start", "nothing happens then"),
        (
            "at start\n  one.lwo snap to off",
            "a track has no lwo, only play",
        ),
        ("at start\n  two.low snap to off", "no track called two"),
        ("at start\n  a.low snap to off", "no track called a"),
        ("at start\n  one.low snap to 3", "one.low to -6db"),
        ("at start\n  one.low snap to -99db", "cannot go to -99db"),
        ("at start\n  one.low -6db", "needs `to`"),
        (
            "at start\n  one.low to off",
            "say `over` how long, or `snap to`",
        ),
        ("at start\n  one.low snap to 0db", "0db is called flat"),
        ("at start\n  crossfader snap to 50%", "50% is called center"),
        ("at start\n  one.low snap to off over 1 bar", "needs `to`"),
        ("at start\n  one.low to off over 0 bars", "not a length"),
        (
            "at start\n  one.low to off for 2 seconds",
            "in bars or beats",
        ),
        ("at start\n  one.fader snap to flat", "or snap to full"),
        ("at start\n  one.key to +5", "one.key to +5 semitones"),
        ("at start\n  one.key to +5 semitones over 1 bar", "at once"),
        ("at start\n  one.key to 2.5 semitones", "one.key to +5"),
        ("at start\n  one.bpm snap to nan", "not a tempo"),
        ("at start\n  one.bpm snap to 1000", "not a tempo"),
        ("at start\n  one.bpm to 120 for 1 bar", "cannot be held"),
        (
            "at start\n  one.play on over 3 beats",
            "one.play on, or off",
        ),
        ("at start\n  one.loop 4", "one.loop 4 beats"),
        ("at start\n  one.loop 100 bars", "16 bars"),
        ("at start\n  one.roll 1 beat", "1/2 beat for 1 bar"),
        ("at start\n  one.sync on", "to somebody, or off"),
        ("at start\n  one.sync to one", "on the other deck"),
        (
            "at start\n  one.cue at 1:00",
            "under `prepare`, such as: cue at",
        ),
        (
            "at start\n  low snap to off",
            "a move starts with crossfader",
        ),
        (
            "at start\n  then after 1 bar",
            "a move starts with crossfader",
        ),
        // With the song playing.
        ("at start\n  one.play on\nat start", "only starts once"),
        ("at start\n  one.play on\nthen after 3 blinks", "blinks"),
        ("at start\n  one.play on\nthen after 3", "8 bars"),
        (
            "at start\n  one.play on\nthen",
            "only an `every` has an end",
        ),
        (
            "at start\n  one.play on\nat two 0:30",
            "no track called two",
        ),
        (
            "at start\n  one.play on\nevery 2 bars",
            "every 2 bars, 8 times",
        ),
        (
            "at start\n  one.play on\nevery 2 seconds, 3 times",
            "every 2 bars, 8 times",
        ),
        (
            "at start\n  one.play on\nevery 2 bars, 3 times",
            "nothing happens then",
        ),
        (
            "at start\n  one.play on\nevery 2 bars, 3 times\n  one.play off",
            "only beats go under",
        ),
        (
            "at start\n  one.play on\nevery 2 bars, 3 times\n  on beat 9",
            "8 beats",
        ),
        (
            "at start\n  one.play on\nevery 2 bars, 3 times\n  on beat 0",
            "the first is beat 1",
        ),
        (
            "at start\n  one.play on\nevery 2 bars, 3 times\n  on beat 3\n    one.play off\n  on beat 2",
            "before the beat above",
        ),
        (
            "at start\n  one.play on\n  one.low snap to off\n    one.mid snap to off",
            "nothing goes under a move",
        ),
        (
            "at start\n  one.play on\n  one.low snap to off\n one.mid snap to off",
            "not indented like",
        ),
        (
            "at start\n  one.play on\nprepare two \"Other\" on deck a",
            "still playing",
        ),
        (
            "at start\n  one.play on\n  one.loop 1 bar\nat one 0:30\n  one.play off",
            "going round",
        ),
        (
            "at start\n  one.play on\n  one.low to off over 2 bars\nthen after 1 bar\n  one.low snap to flat",
            "line 4 is not done with it",
        ),
        (
            "at start\n  one.play on\n  one.low to off for 2 bars\nthen after 1 bar\n  one.low snap to flat",
            "line 4 is not done with it",
        ),
        (
            "at start\n  one.play on\n  one.loop 1 bar\n  one.roll 1 beat for 1 bar",
            "going round a loop already",
        ),
        (
            "at start\n  one.play on\n  one.low to off for 2 bars\nthen after 1 second\n  one.play off",
            "in bars or beats",
        ),
        // What can be read, but would go wrong.
        ("at start\n  one.jump to 1:00", "`cue at`"),
        (
            "at one 0:30\n  one.play on",
            "the first moment of a mix is `at start`",
        ),
    ];
    for (text, expected) in mistakes {
        let text = format!("{one}{text}");
        let error = Mix::parse(&text).expect_err(&text);
        let message = format!("{error:#}");
        assert!(message.contains(expected), "{text}: {message}");
        let found = (1..=text.lines().count()).rev().take(2);
        let is_found = found.map(|line| message.contains(&format!("line {line}:")));
        assert!(is_found.into_iter().any(|is| is), "{text}: {message}");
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
