//! When everything happens.

use crate::rig::{read, told};
use language::Does;

const SONGS: &str = "prepare \"A\" as a on deck a\n  mark 1:00 as drop\n  low to -6db\n\
                     prepare \"B\" as b on deck b\nat start\n  tempo to 120\n";

/// What is told of a mix after its start.
fn after_start(text: &str) -> Vec<String> {
    let told = told(&format!("{SONGS}{text}"));
    let start = told.iter().position(|line| line == "0 start").unwrap();
    told[start + 2..].to_vec()
}

#[test]
fn all_that_is_under_a_moment_is_counted_from_it() {
    let text = "  on beat 2.5\n    a.play\n  after 2 bars\n    b.play\n    on beat 3\n      b.stop\n  after 3 bars\n    a.stop\n";
    let expected = ["1.5 a.play", "8 b.play", "10 b.stop", "12 a.stop"];
    assert_eq!(after_start(text), expected);
}

/// What is repeated goes on beside everything else, and at the same time comes first, as it is written.
#[test]
fn rounds_go_on_beside_the_rest() {
    let text = "  every 1 bar for 3 bars\n    a.play\n    on beat 3\n      a.stop\n  \
                after 1 bar\n    b.play\n  after 3 bars\n    b.stop\n";
    let expected = [
        "0 a.play",
        "2 a.stop",
        "4 a.play",
        "4 b.play",
        "6 a.stop",
        "8 a.play",
        "10 a.stop",
        "12 b.stop",
    ];
    assert_eq!(after_start(text), expected);

    // Several at once keep to their own time, from wherever they start.
    let text = "  every 3 beats for 6 beats\n    a.play\n  after 1 bar\n    every 1/2 beat for 1 beat\n      b.play\n";
    assert_eq!(
        after_start(text),
        ["0 a.play", "3 a.play", "4 b.play", "4.5 b.play"]
    );
}

/// It goes back to where it was last put by then, though that was written further down.
#[test]
fn what_is_held_goes_back() {
    let text = "  every 1 bar for 2 bars\n    on beat 2\n      a.low to off for 1 beat\n  \
                after 1 bar\n    a.low to +3db\n";
    let expected = [
        "1 a.CONTROL low off 1 beat",
        "2 a.back to -6db",
        "4 a.CONTROL low +3db",
        "5 a.CONTROL low off 1 beat",
        "6 a.back to +3db",
    ];
    assert_eq!(after_start(text), expected);

    // Nobody said where it was, so it was at rest. It lets go before anything else happens then.
    let text = "  b.low to off for 1 bar\n  b.roll 1/2 beat for 2 beats\n  after 1 bar\n    b.low to -3db\n";
    let expected = [
        "0 b.CONTROL low off 1 bar",
        "0 b.roll 1/2 beat 2 beats",
        "2 b.back",
        "4 b.back to flat",
        "4 b.CONTROL low -3db",
    ];
    assert_eq!(after_start(text), expected);

    // The tempo has no rest, so it has to have been somewhere.
    let text = "prepare \"A\" as a on deck a\nat start\n  tempo to 120 for 1 bar\n";
    let error = read(text).unwrap_err();
    assert!(
        error.row == 2 && error.problem.contains("where tempo is"),
        "{error}"
    );
}

/// The next place in a song is not listened for until all that is under the last moment is over: its
/// last round, and whatever is held.
#[test]
fn moments_wait_for_the_one_before() {
    let waited = |text: &str| {
        let mix = read(&format!("{SONGS}{text}at a.drop\n  a.stop\n")).unwrap();
        let start = mix.lines.iter();
        let start = start.skip_while(|line| !matches!(line.does, Does::At(None)));
        let beats = start.skip(1).map_while(|line| match line.does {
            Does::At(_) => None,
            Does::Wait { beats, .. } => Some(beats),
            _ => Some(0.0),
        });
        beats.sum::<f64>()
    };
    assert_eq!(
        waited("  every 2 bars for 4 bars\n    on beat 1.5\n      b.play\n"),
        16.0
    );
    assert_eq!(
        waited("  b.low to off for 3 bars\n  after 1 bar\n    b.play\n"),
        12.0
    );
    // One that only moves goes on moving.
    assert_eq!(
        waited("  b.low to off over 3 bars\n  after 1 bar\n    b.play\n"),
        4.0
    );
}

/// Thirds are never exact, and must not come apart where they should meet.
#[test]
fn lengths_that_add_up_end_together() {
    let text =
        "  every 1/3 beat for 1 bar\n    a.low to off for 1/3 beat\n  after 1 bar\n    a.play\n";
    let told = after_start(text);
    let backs = told.iter().filter(|line| line.contains("back"));
    assert_eq!(backs.count(), 12);
    assert!(told.last().unwrap().ends_with("a.play"), "{told:?}");
    let mix = read(&format!("{SONGS}{text}")).unwrap();
    let waits = mix.lines.iter().filter_map(|line| match line.does {
        Does::Wait { beats, .. } => Some(beats),
        _ => None,
    });
    assert!((waits.sum::<f64>() - 4.0).abs() < 1e-9);
}

/// Only a move puts something somewhere, not whatever else a package says of it.
#[test]
fn a_check_does_not_change_where_things_go_back_to() {
    let told = told(&format!(
        "import lab\n{SONGS}  tempo to 110\n  lab.expect tempo == 120\n  tempo to 130 for 1 beat\n",
    ));
    assert!(told.last().unwrap().contains("back to 110"), "{told:?}");
}

/// A few lines cannot ask for more than there is memory for.
#[test]
fn a_mix_does_only_so_much() {
    let rounds = "  every 1/8 beat for 30 bars\n    a.play\n".repeat(100);
    let error = read(&format!("{SONGS}{rounds}")).unwrap_err();
    assert!(error.problem.contains("more than 50000"), "{error}");
}
