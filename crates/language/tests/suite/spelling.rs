//! There is one way to write everything: whatever else means the same is told what that is.

use crate::rig::read;

/// Where a line goes, how it is written, and other ways that someone might try.
const SPELLINGS: &[(&str, &str, &[&str])] = &[
    // Lengths are in bars if they are whole, or else in beats, in the lowest terms.
    (
        "move",
        "s.loop 1 bar",
        &[
            "s.loop 4 beats",
            "s.loop 1 bars",
            "s.loop 1.0 bar",
            "s.loop 01 bar",
        ],
    ),
    (
        "move",
        "s.loop 3 beats",
        &["s.loop 3/4 bar", "s.loop 3 beat", "s.loop 6/2 beats"],
    ),
    (
        "move",
        "s.loop 1/2 beat",
        &[
            "s.loop 0.5 beat",
            "s.loop 2/4 beat",
            "s.loop 1/2 beats",
            "s.loop 1/8 bar",
        ],
    ),
    (
        "move",
        "s.loop 3/2 beats",
        &["s.loop 1.5 beats", "s.loop 3/2 beat"],
    ),
    ("move", "s.loop 1/3 beat", &["s.loop 2/6 beat"]),
    // What has a name is called that, and a sign is there when it could be the other one.
    (
        "move",
        "s.low to flat",
        &["s.low to 0db", "s.low to +0db", "s.low to -0db"],
    ),
    (
        "move",
        "s.low to off",
        &["s.low to -26db", "s.low to -26.0db"],
    ),
    (
        "move",
        "s.low to +5db",
        &["s.low to 5db", "s.low to +5.0db", "s.low to +05db"],
    ),
    (
        "move",
        "s.key to +1 semitone",
        &["s.key to +1 semitones", "s.key to 1 semitone"],
    ),
    ("move", "s.key to -2 semitones", &["s.key to -2 semitone"]),
    (
        "move",
        "tempo to 127.5",
        &["tempo to 127.50", "tempo to +127.5", "tempo to 0127.5"],
    ),
    // Places in a track are as a clock shows them.
    (
        "setting",
        "cue at 2:05",
        &["cue at 02:05", "cue at 2:5", "cue at 2:05.0"],
    ),
    (
        "setting",
        "cue at 0:07.5",
        &["cue at 0:7.5", "cue at 0:07.50"],
    ),
    // Marks go no finer than anyone could hear.
    ("setting", "cue at 2:43.7", &["cue at 2:43.7001"]),
    (
        "block",
        "wait 1.5 seconds",
        &["wait 1.50 seconds", "wait 1.5 second", "wait 3/2 seconds"],
    ),
    ("block", "wait 2 bars", &["wait 8 beats"]),
    (
        "block",
        "expect no row 3",
        &["expect no row 03", "expect no row +3"],
    ),
    (
        "block",
        "move -40 by 0.5",
        &["move -40.0 by 0.5", "move -40 by +0.5", "move -40 by 0.50"],
    ),
    ("block", "move 0 by 1", &["move -0 by 1"]),
    ("at the left", "at s.drop", &[]),
    ("at the left", "import lab as test", &[]),
];

fn placed(place: &str, line: &str) -> String {
    const SONG: &str = "prepare \"Song\" as s on deck a\n  mark 1:00 as drop\n";
    match place {
        "move" => format!("{SONG}at start\n  {line}\n"),
        "setting" => format!("{SONG}  {line}\n"),
        "block" => format!("import lab\nlab.test \"It\"\n  {line}\n"),
        _ if line.starts_with("import") => format!("{line}\n"),
        _ => format!("{SONG}at start\n  s.play\n{line}\n  s.stop\n"),
    }
}

#[test]
fn everything_is_written_one_way() {
    for (place, right, others) in SPELLINGS {
        if let Err(error) = read(&placed(place, right)) {
            panic!("{right}: {error}");
        }
        for other in *others {
            let error = read(&placed(place, other)).expect_err(other);
            let told = format!("it is written: {}", right.trim_start_matches("s."));
            assert!(error.problem == told, "{other}: {error}");
        }
    }
}

/// Every tenth of everything that a control can be at is read, and is written as it was.
#[test]
fn an_amount_is_what_it_says() {
    for tenth in -260..=60 {
        let amount = f64::from(tenth) / 10.0;
        let written = match tenth {
            -260 => "off".into(),
            0 => "flat".into(),
            _ if tenth > 0 => format!("+{amount}db"),
            _ => format!("{amount}db"),
        };
        let mix = read(&placed("move", &format!("s.low to {written}")));
        let mix = mix.unwrap_or_else(|error| panic!("{error}"));
        let says = mix.lines.iter().filter_map(|line| match &line.does {
            language::Does::Say(say) => say.values.last(),
            _ => None,
        });
        let levels = says.map(|value| match value {
            language::Value::Level(language::Level::Amount(level, _)) => *level,
            other => panic!("{other:?}"),
        });
        assert_eq!(levels.collect::<Vec<_>>(), [amount]);
    }
}

/// Only what goes between words, before them or after a line is up to whoever writes it.
#[test]
fn room_and_notes_mean_nothing() {
    let plain = "prepare \"A # b\" as s on deck a\nat start\n  s.play\n  s.low to off";
    let roomy = "\u{feff}# First\r\n\r\nprepare  \"A # b\"   as s on deck a   # A song\r\n   \t\r\n\
                 at start\r\n# Not indented\r\n       s.play# no\r\n       s.low to off  \r\n";
    // A `#` in a word does not start a note.
    assert!(read(roomy).is_err());
    let roomy = roomy.replace("s.play# no", "s.play # now");
    let told = |text: &str| crate::rig::told(text);
    assert_eq!(told(&roomy), told(plain));
}
