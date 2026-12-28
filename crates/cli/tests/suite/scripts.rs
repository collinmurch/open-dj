use app::{Act, Control, KEYMAP, Mix};
use cli::{Aim, Script, e2e, fuzz, run_all};
use engine::{Moment, Step};
use language::{Say, Value};
use std::{collections::BTreeSet, fs, path::Path, path::PathBuf, thread};

/// Does something with a folder of its own, which is only left there if it goes wrong.
fn within(name: &str, act: impl FnOnce(&Path) -> anyhow::Result<()>) {
    let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    act(&output).unwrap_or_else(|error| panic!("{error:?}"));
    fs::remove_dir_all(output).unwrap();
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
    let paths = paths.collect::<Vec<_>>();
    within("scripts", |output| run_all(&paths, output, Aim::Check));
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
            let name = format!("mix-{}", path.file_stem().unwrap().to_string_lossy());
            scope.spawn(move || within(&name, |output| perform(&path, output)));
        }
    });
}

fn perform(path: &Path, output: &Path) -> anyhow::Result<()> {
    let mix = Mix::parse(&fs::read_to_string(path)?)?;
    let titles = mix.lines.iter().filter_map(|line| match &line.act {
        Act::Load(_, title) => Some(title),
        _ => None,
    });
    let songs = titles.zip([129, 126, 125].into_iter().cycle());
    let songs = songs.map(|(title, bpm)| format!("\"{title}, {bpm} bpm, 400 seconds\""));
    let mut script = Script::new(output.to_owned(), None)?;
    script.line(&format!("library {}", songs.collect::<Vec<_>>().join(", ")))?;
    script.line(&format!("perform \"{}\"", path.display()))?;
    // Until the first song is read, there is nothing to hear.
    script.line("wait 1 second")?;
    script.session_mut().finish_performing(true)?;
    // Less than a beat, as a last fade ends in a moment of silence.
    script.line("expect gap on main < 100ms")
}

/// Whichever line is clicked, however often, and whatever the mix was doing: it leads to one place. Of
/// what is repeated, that is the first time.
#[test]
fn every_line_of_a_mix_leads_to_one_place() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/mixes");
    let mixes = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file());
    thread::scope(|scope| {
        for path in mixes {
            let name = format!("lines-{}", path.file_stem().unwrap().to_string_lossy());
            scope.spawn(move || within(&name, |output| click_every_line(&path, output)));
        }
    });
}

fn click_every_line(path: &Path, output: &Path) -> anyhow::Result<()> {
    let mix = Mix::parse(&fs::read_to_string(path)?)?;
    let name = path.file_stem().unwrap().to_string_lossy();
    let mut script = Script::new(output.to_owned(), None)?;
    // Tall enough for all of the text.
    script.line("resize 1280 by 1600")?;
    script.line(
        "library \"Glass Harbour, 124 bpm, 60 seconds\", \"Night Bus, 128 bpm, 60 seconds\"",
    )?;
    script.line(&format!("perform \"{}\"", path.display()))?;
    script.line("wait 1 second")?;
    // What is before the start of a mix, and at it, is over as soon as it starts.
    let waits = |act: &Act| match act {
        Act::Step(Step::Wait(moment)) => *moment != Moment::Beats(0.0),
        _ => false,
    };
    let first = mix.lines.iter().find(|line| waits(&line.act)).unwrap().row + 1;
    for line in 1..=mix.lines.iter().map(|line| line.row + 1).max().unwrap() {
        let next = mix.lines.iter().find(|next| next.row + 1 >= line).unwrap();
        // Playing, it goes on from there, and paused, it waits there.
        for (toggle, button) in [
            ("wait 0.1 seconds", "Pause"),
            ("click play everything", "Play"),
        ] {
            script.line(toggle)?;
            let mut places = Vec::new();
            for _ in 0..2 {
                script.line("wait 0.7 seconds")?;
                script.line(&format!("click line {line}"))?;
                script.line("wait 0.2 seconds")?;
                script.line(&format!(
                    "expect current line == {}",
                    first.max(next.row + 1)
                ))?;
                script.line(&format!("expect play everything == \"{button}\""))?;
                let mut facts = script.session().facts()?;
                // How it sounds, and what is pointed at, depends on what was before.
                facts.retain(|name, _| {
                    name == "crossfader" || name.ends_with("deck a") || name.ends_with("deck b")
                });
                places.push(facts);
            }
            assert_eq!(places[0], places[1], "{name}, line {line}");
        }
        script.line("click play everything")?;
        script.line("wait 0.1 seconds")?;
    }
    Ok(())
}

/// What reads well, but could not be done with the decks as they would be by then: what follows these
/// lines, which of its lines is wrong, and why.
const PREPARED: &str = "\
prepare \"One\" as one on deck a
  mark 0:30 as middle
prepare \"Two\" as two on deck b
at start
  one.play
";

const IMPOSSIBLE: &[(&str, usize, &str)] = &[
    ("prepare \"Three\" as three on deck a", 1, "still playing"),
    (
        "  after 1 bar\n    one.stop\nat one.middle\n  two.play",
        3,
        "it is not playing",
    ),
    (
        "  one.loop 1 bar\nat one.middle\n  two.play",
        2,
        "going round a loop",
    ),
    (
        "  one.loop 1 bar\n  one.roll 1 beat for 1 bar",
        2,
        "going round a loop already",
    ),
    (
        "  after 1 bar\n    one.stop\n  after 2 bars\n    one.jump to middle",
        4,
        "cue at 2:25",
    ),
    (
        "  one.low to off\n  one.low to flat",
        2,
        "line 6 has just put it somewhere else",
    ),
    (
        "at one.middle\n  two.play\nat one.middle\n  two.stop",
        3,
        "past there already",
    ),
    (
        "  after 1 bar\n    one.stop\nprepare \"Three\" as three on deck a\n  loop 1 bar\n  cue at 0:10",
        5,
        "`cue at` goes before `loop`",
    ),
    (
        "  after 1 bar\n    one.stop\nprepare \"Three\" as three on deck a\n  low to off\n  low to flat",
        5,
        "line 9 has just put it somewhere else",
    ),
    ("  one.key to +1.5 semitones", 1, "whole semitones"),
    (
        "  one.low to off\n  one.low to flat over 1 bar\n  one.low to off",
        3,
        "line 7 is not done with it",
    ),
    (
        "  one.low to off for 2 bars\n  after 1 bar\n    one.low to flat",
        3,
        "line 6 is not done with it",
    ),
    (
        "  tempo to 120 over 2 bars\n  after 1 bar\n    tempo to 125",
        3,
        "line 6 is not done with it",
    ),
    // What is repeated runs beside what comes after it is written.
    (
        "  every 1 bar for 4 bars\n    one.low to off for 2 beats\n  after 2 bars\n    one.low to flat",
        4,
        "line 7 is not done with it",
    ),
];

#[test]
fn what_could_not_be_done_is_found_before_it_starts() {
    let rows = PREPARED.lines().count();
    for (text, line, expected) in IMPOSSIBLE {
        let text = format!("{PREPARED}{text}\n");
        let message = format!("{:#}", Mix::parse(&text).expect_err(&text));
        assert!(message.contains(expected), "{text}: {message}");
        let line = format!("line {}:", rows + line);
        assert!(message.contains(&line), "{text}: {message}");
    }
}

/// So nothing is in the language that nobody needs.
#[test]
fn every_word_control_and_key_appears_in_a_script() {
    let grammar = e2e::grammar().unwrap();
    let mut used = BTreeSet::new();
    let mut moved = BTreeSet::new();
    let mut keys = BTreeSet::new();
    let mut note = |say: &Say| {
        used.insert(say.pattern);
        for value in &say.values {
            match value {
                Value::Control(name) if !say.pattern.starts_with("expect") => {
                    moved.insert(name.clone());
                }
                Value::Text(key) => {
                    keys.insert(key.clone());
                }
                _ => {}
            }
        }
    };
    for (path, source) in scripts() {
        let mix = Mix::parse_with(&source, &grammar);
        let mix = mix.unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for line in &mix.lines {
            match &line.act {
                Act::Say(say) => note(say),
                Act::Block(say, says) => [say].into_iter().chain(says).for_each(&mut note),
                Act::Load(..) | Act::Step(_) => {}
            }
        }
    }
    let words = e2e::package().forms.into_iter().map(|form| form.pattern);
    // For real music, and for trying things by hand.
    let by_hand = [e2e::FOLDER, e2e::STATE];
    let words = words.filter(|pattern| !by_hand.contains(pattern) && !used.contains(pattern));
    let controls = Control::all().map(|control| control.to_string());
    let controls = controls.filter(|name| !moved.contains(name));
    let unused = KEYMAP.iter().map(|(key, _)| (*key).to_owned());
    let unused = unused.filter(|key| !keys.contains(key));
    let unused = words.map(str::to_owned).chain(controls).chain(unused);
    assert_eq!(unused.collect::<Vec<_>>(), [""; 0]);
}

#[test]
fn random_use_breaks_nothing() {
    thread::scope(|scope| {
        for seed in 1..=4 {
            scope.spawn(move || {
                within(&format!("fuzz-{seed}"), |output| {
                    fuzz(output.to_owned(), seed, 150)
                });
            });
        }
    });
}

#[test]
fn a_wrong_expectation_fails_and_leaves_evidence() {
    within("wrong", |output| {
        let evidence = output.join("failure.png");
        let mut script = Script::new(output.to_owned(), None).unwrap();
        let error = script.run(
            "wrong",
            &format!("{}  key \"2\"\n  expect play on deck a == on", Script::HEAD),
        );
        let message = format!("{:#}", error.unwrap_err());
        assert!(message.contains("line 5: expect play"), "{message}");
        assert!(message.contains("play on deck a is off"), "{message}");
        assert!(evidence.exists());
        for mistake in [
            "expect plya on deck a == on",
            "key \"j\"",
            "click lod on deck a",
            "drag play on deck a to on",
            "expect low on deck a == 0.01db",
        ] {
            assert!(script.line(mistake).is_err(), "{mistake} was accepted");
        }
        Ok(())
    });
}

#[test]
fn a_changed_screen_fails_against_its_golden() {
    within("changed", |output| {
        let golden = output.join("golden");
        let mut bless = Script::new(output.join("screen"), Some((golden.clone(), true))).unwrap();
        bless.line("shot \"screen\"").unwrap();
        let mut script = Script::new(output.join("screen"), Some((golden, false))).unwrap();
        script.line("shot \"screen\"").unwrap();
        script.line("drag fader on deck a to 90%").unwrap();
        assert!(script.line("shot \"screen\"").is_err());
        Ok(())
    });
}
