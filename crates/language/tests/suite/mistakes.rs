//! What is wrong is found on its own line, and says what to write.

use crate::rig::read;

/// What follows a line that imports and one that prepares, so the first of these is line 3.
const MISTAKES: &[(&str, usize, &str)] = &[
    // Lines and what is under them.
    (
        "at start\n  one.play\n    one.stop",
        5,
        "nothing goes under",
    ),
    ("at start\n    one.play\n  one.stop", 5, "not indented like"),
    ("at start\n\tone.play", 4, "not tabs"),
    ("at start\n  one.play\u{a0}now", 4, "only spaces go"),
    ("at start", 3, "what happens then goes under it"),
    (
        "at start\n  after 1 bar",
        4,
        "what happens then goes under it",
    ),
    ("section \"A\"\n  one.play", 4, "nothing goes under"),
    ("lab.test \"A\"", 3, "goes under it"),
    ("section \"A", 3, "a quote that never ends"),
    ("section \"A\"\"B\"", 3, "a space goes before"),
    ("section \"\"", 3, "has a title"),
    ("prepare \"\" as two on deck b", 3, "has a title"),
    // Where things go.
    ("one.play", 3, "goes under a moment"),
    ("play", 3, "such as: somebody.play"),
    ("tempo to 120", 3, "goes under a moment"),
    ("after 1 bar\n  one.play", 3, "goes under a moment"),
    ("cue at 0:10", 3, "goes under `prepare`"),
    ("import lab", 3, "come before all else"),
    ("at start\n  play", 4, "somebody.play"),
    ("at start\n  low to off", 4, "somebody.low to -6db"),
    ("at start\n  cue at 0:10", 4, "goes under `prepare`"),
    ("at start\n  at one.drop", 4, "goes at the left"),
    ("at start\n  one.tempo to 120", 4, "of the whole mix"),
    ("at start\n  one.after 1 bar", 4, "of the whole mix"),
    ("at start\n  one.cue at 0:10", 4, "goes under `prepare`"),
    (
        "prepare \"Two\" as two on deck b\n  play",
        4,
        "goes under a moment",
    ),
    (
        "prepare \"Two\" as two on deck b\n  two.low to off",
        4,
        "without its name",
    ),
    ("lab.test \"A\"\n  one.play", 4, "only what lab has"),
    ("lab.test \"A\"\n  after 1 bar", 4, "only what lab has"),
    ("lab.expect no row 1", 3, "`expect` is not `test`"),
    // Words.
    ("play one", 3, "somebody.play"),
    ("dance", 3, "`dance` is not `import`"),
    (
        "at start\n  one.dance",
        4,
        "`dance` is not `play`, `stop`, `jump`, `loop`, `roll`, `low` or `key`",
    ),
    ("at start\n  one.play on", 4, "nothing goes after `play`"),
    (
        "at start\n  one.low -6db",
        4,
        "after `low` goes `to`, such as: one.low to -6db",
    ),
    ("at start\n  one.low to", 4, "goes on with a value"),
    (
        "at start\n  one.low to off over",
        4,
        "goes on with a length",
    ),
    (
        "at start\n  one.low to off gently",
        4,
        "goes `over` or `for`",
    ),
    ("at start\n  one.jump verse", 4, "after `jump` goes `to`"),
    ("at start\n  one.", 4, "after the dot"),
    ("at start\n  .play", 4, "a name goes before the dot"),
    (
        "at start\n  One.play",
        4,
        "nothing is called One, only lab, one",
    ),
    ("prepare \"Two\" as Two on deck b", 3, "cannot be a name"),
    ("prepare \"Two\" as two.b on deck b", 3, "cannot be a name"),
    ("prepare \"Two\" as 2 on deck b", 3, "cannot be a name"),
    (
        "prepare \"Two\" as \"two\" on deck b",
        3,
        "cannot be a name",
    ),
    ("prepare two on deck b", 3, "in double quotes"),
    // What it says to write can be written there.
    (
        "at start\n  one.low to off over 0.5 bars",
        4,
        "it is written: one.low to off over 2 beats",
    ),
    ("prepare \"Two\" on deck b", 3, "goes `as`"),
    (
        "prepare \"Two\" as two on deck c",
        3,
        "the decks are a and b",
    ),
    // Values.
    (
        "at start\n  one.low to loud",
        4,
        "low can be off, flat, or -26db to +6db",
    ),
    ("at start\n  one.low to -6", 4, "low can be"),
    ("at start\n  one.low to -99db", 4, "low can be"),
    ("at start\n  one.low to nandb", 4, "low can be"),
    ("at start\n  one.key to +5", 4, "+12 semitones"),
    ("at start\n  tempo to inf", 4, "20 to 300"),
    ("at start\n  tempo to 1e2", 4, "20 to 300"),
    ("at start\n  one.loop 4", 4, "in bars or beats"),
    ("at start\n  one.loop 0 beats", 4, "in bars or beats"),
    ("at start\n  one.loop 1/0 beat", 4, "in bars or beats"),
    ("at start\n  one.loop -1 beat", 4, "in bars or beats"),
    ("at start\n  one.loop 1 second", 4, "in bars or beats"),
    (
        "at start\n  one.loop 1/64 beat",
        4,
        "smallest part of a beat",
    ),
    ("at start\n  one.loop 9999 bars", 4, "at most 1000 bars"),
    (
        "prepare \"Two\" as two on deck b\n  cue at 145",
        4,
        "such as 2:25",
    ),
    (
        "prepare \"Two\" as two on deck b\n  cue at 1:75",
        4,
        "such as 2:25",
    ),
    (
        "prepare \"Two\" as two on deck b\n  cue at 1:-5",
        4,
        "such as 2:25",
    ),
    (
        "lab.test \"A\"\n  expect no row -1",
        4,
        "after `expect no` goes",
    ),
    ("lab.test \"A\"\n  expect row 1 == off", 4, "holds nothing"),
    (
        "lab.test \"A\"\n  expect play on deck a == maybe",
        4,
        "on or off",
    ),
    (
        "lab.test \"A\"\n  expect message == hello",
        4,
        "in double quotes",
    ),
    (
        "lab.test \"A\"\n  look at row 1 row 2",
        4,
        "a comma goes between",
    ),
    (
        "lab.test \"A\"\n  look at row 1,",
        4,
        "after `look at row 1,`",
    ),
    // Moments.
    (
        "at one.drop\n  one.play",
        3,
        "the first moment of a mix is `at start`",
    ),
    (
        "at start\n  one.play\nat start\n  one.stop",
        5,
        "starts on line 3 already",
    ),
    (
        "at start\n  one.play\nat drop\n  one.stop",
        5,
        "a song and its mark",
    ),
    (
        "at start\n  one.play\nat lab.drop\n  one.stop",
        5,
        "lab is a package",
    ),
    ("at start\n  after 2 beats\n    one.play", 4, "whole bars"),
    (
        "at start\n  after 2 bars\n    one.play\n  after 2 bars\n    one.stop",
        6,
        "no later than",
    ),
    (
        "at start\n  after 2 bars\n    after 1 bar\n      one.play",
        5,
        "goes under `at`",
    ),
    (
        "at start\n  after 2 bars\n    one.play\n  one.stop",
        6,
        "first goes what happens then",
    ),
    (
        "at start\n  on beat 1\n    one.play",
        4,
        "beat 1 is the moment",
    ),
    (
        "at start\n  on beat 0.5\n    one.play",
        4,
        "there are 4 beats in a bar",
    ),
    (
        "at start\n  on beat 5\n    one.play",
        4,
        "what is later goes under `after`",
    ),
    (
        "at start\n  on beat 3\n    one.play\n  on beat 2\n    one.stop",
        6,
        "no later than",
    ),
    (
        "at start\n  on beat 3\n    on beat 2\n      one.play",
        5,
        "does not go under another",
    ),
    (
        "at start\n  every 2 bars for 5 bars\n    one.play",
        4,
        "come out even",
    ),
    (
        "at start\n  every 2 bars for 2 bars\n    one.play",
        4,
        "only one round",
    ),
    (
        "at start\n  every 4 bars for 2 bars\n    one.play",
        4,
        "come out even",
    ),
    (
        "at start\n  every 1/32 beat for 1000 bars\n    one.play",
        4,
        "a thousand rounds",
    ),
    (
        "at start\n  every 2 bars for 4 bars\n    on beat 9\n      one.play",
        5,
        "8 beats in a round",
    ),
    (
        "at start\n  every 2 bars for 4 bars\n    every 1 bar for 2 bars\n      one.play",
        5,
        "under `at` or `after`",
    ),
];

#[test]
fn a_mistake_is_found_where_it_is() {
    let before = "import lab\nprepare \"One\" as one on deck a\n";
    let mut missed = Vec::new();
    for (text, line, expected) in MISTAKES {
        match read(&format!("{before}{text}")) {
            Err(error) if error.problem.contains(expected) && error.row + 1 == *line => {}
            Err(error) => missed.push(format!("{text}\n=> {error}\nnot line {line}: {expected}")),
            Ok(_) => missed.push(format!("{text}\n=> was accepted")),
        }
    }
    assert!(missed.is_empty(), "{}", missed.join("\n\n"));
}

#[test]
fn an_import_is_checked_too() {
    let mistakes = [
        ("import dance", "no package called dance here, only lab"),
        // Neither is a package that anyone has to import.
        ("import mixing", "no package called mixing"),
        ("import language", "no package called language"),
        ("import lab as lab", "it is written: import lab"),
        (
            "import lab\nimport lab as other",
            "imported already, on line 1",
        ),
        ("  import lab", "starts at the left"),
    ];
    for (text, expected) in mistakes {
        let error = read(text).expect_err(text);
        assert!(error.problem.contains(expected), "{text}\n{error}");
    }
    // A package is only called what it is called here.
    let error = read("import lab as test\nlab.test \"A\"\n  expect no row 1").unwrap_err();
    assert!(
        error.problem.contains("nothing is called lab, only test"),
        "{error}"
    );
}
