//! A name can be anything, as nothing else is ever where a name goes.

use crate::rig::{grammar, read, tell, told};
use std::collections::BTreeSet;

const MIX: &str = "\
import lab as PACKAGE
prepare \"One\" as SONG on deck a
  mark 1:00 as MARK
  low to off
at start
  tempo to 127
  SONG.play
  SONG.low to flat for 1 bar
  after 2 bars
    SONG.jump to MARK
    PACKAGE.expect tempo == 127
at SONG.MARK
  SONG.loop off
  tempo to 128
PACKAGE.test \"It\"
  tempo \"fast\"
  expect no row 3
";

/// Every word that the language or a package has, wherever it is from.
fn every_word() -> BTreeSet<String> {
    let grammar = grammar();
    let mut words = BTreeSet::new();
    for package in grammar.packages() {
        words.insert(package.name.to_owned());
        let patterns = package.forms.iter().map(|form| form.pattern);
        let names = package.things.iter().map(|thing| thing.name.as_str());
        for text in patterns.chain(names) {
            words.extend(text.split(' ').map(str::to_owned));
        }
    }
    // And those that values are written with.
    let others = "a b on off flat bar bars beat beats second seconds semitone semitones db n";
    words.extend(others.split(' ').map(str::to_owned));
    words.retain(|word| word.bytes().all(|byte| byte.is_ascii_lowercase()));
    words
}

#[test]
fn a_name_can_be_any_word_of_the_language() {
    let named = |song: &str, mark: &str, package: &str| {
        let text = MIX.replace("SONG", song).replace("MARK", mark);
        let text = text.replace("PACKAGE", package);
        let mut mix = read(&text).unwrap_or_else(|error| panic!("{error}"));
        // What happens is the same, whatever it is all called.
        mix.songs[0].name = "it".into();
        tell(&mix)
    };
    let usual = named("somebody", "drop", "test");
    let words = every_word();
    assert!(words.len() > 40, "{words:?}");
    for word in &words {
        assert_eq!(named(word, "drop", "other"), usual, "a song called {word}");
        assert_eq!(
            named("somebody", word, "other"),
            usual,
            "a mark called {word}"
        );
        if word != "lab" {
            assert_eq!(
                named("somebody", "drop", word),
                usual,
                "a package called {word}"
            );
        }
    }
}

/// Two things in a file never have the same name, however long ago the first was there.
#[test]
fn a_name_means_one_thing() {
    let clashes = [
        ("prepare \"Two\" as one on deck b", "line 2"),
        (
            "prepare \"Two\" as two on deck a\nprepare \"Three\" as one on deck a",
            "line 2",
        ),
        ("prepare \"Two\" as lab on deck b", "line 1"),
        (
            "prepare \"Two\" as two on deck b\n  mark 1:00 as a\n  mark 2:00 as a",
            "already",
        ),
    ];
    for (text, expected) in clashes {
        let text = format!("import lab\nprepare \"One\" as one on deck a\n{text}");
        let error = read(&text).expect_err(&text);
        let last = text.lines().count() - 1;
        assert!(
            error.row == last && error.problem.contains(expected),
            "{error}"
        );
    }
    // Each song has marks of its own, and may be called what one of them is.
    let text = "prepare \"One\" as one on deck a\n  mark 1:00 as two\nprepare \"Two\" as two on \
                deck b\n  mark 2:00 as two\nat start\n  one.jump to two\n  two.jump to two\n";
    assert_eq!(told(text)[3..], ["0 one.jump 1:00", "0 two.jump 2:00"]);
}

#[test]
fn a_name_is_there_from_where_it_is_introduced_until_it_is_gone() {
    let mistakes = [
        (
            "at start\n  two.play\nprepare \"Two\" as two on deck b",
            3,
            "nothing is called two, only one",
        ),
        (
            "prepare \"Two\" as two on deck a\nat start\n  one.play",
            4,
            "gone from its deck since line 2",
        ),
        (
            "at start\n  one.play\nat one.drop\n  one.stop",
            4,
            "write such as: mark 2:43.7 as drop",
        ),
        (
            "  mark 1:00 as verse\nat start\n  one.jump to drop",
            4,
            "no mark called drop, only verse",
        ),
        (
            "at start\n  lab.expect no row 1",
            3,
            "nothing is called lab",
        ),
    ];
    for (text, line, expected) in mistakes {
        let text = format!("prepare \"One\" as one on deck a\n{text}");
        let error = read(&text).expect_err(&text);
        assert!(
            error.row + 1 == line && error.problem.contains(expected),
            "{error}"
        );
    }
}
