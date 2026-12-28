//! Whether two hands can play anything: the left on the keys, and the right on the trackpad.

use app::{CHORDS, Control, KEYMAP, KeyAction};
use cli::{Session, reach::can_hold};
use language::Level;
use std::{fs, path::Path, thread};

/// A slider, its key, and whether that needs option.
type Slider = (Control, &'static str, bool);

fn sliders() -> Vec<Slider> {
    let alone = KEYMAP.map(|(key, action)| (key, action, false));
    let with_option = CHORDS.iter().filter(|(held, ..)| *held == "alt");
    let with_option = with_option.map(|(_, key, action)| (*key, *action, true));
    let keys = alone.into_iter().chain(with_option);
    let sliders = keys.filter_map(|(key, action, option)| match action {
        KeyAction::Ride(control) => control.rest().map(|_| (control, key, option)),
        _ => None,
    });
    sliders.collect()
}

/// These share a key, so one hand has to come before the other. Think hard before adding to them.
const APART: [(&str, &str); 6] = [
    ("low on deck a", "key on deck a"),
    ("fader on deck a", "trim on deck a"),
    ("filter on deck a", "echo on deck a"),
    ("low on deck b", "key on deck b"),
    ("fader on deck b", "trim on deck b"),
    ("filter on deck b", "echo on deck b"),
];

#[test]
fn any_two_sliders_can_be_moved_together_and_apart() {
    let sliders = sliders();
    assert_eq!(sliders.len(), 20, "a slider has no key: {sliders:?}");
    let pairs = sliders.iter().enumerate();
    let pairs = pairs.flat_map(|(index, one)| {
        let others = &sliders[index + 1..];
        others.iter().map(move |other| (*one, *other))
    });
    let (shared, pairs) = pairs.partition::<Vec<_>, _>(|(one, other)| one.1 == other.1);
    let shared = shared
        .iter()
        .map(|(one, other)| (one.0.to_string(), other.0.to_string()));
    let expected = APART.map(|(one, other)| (one.to_owned(), other.to_owned()));
    assert_eq!(shared.collect::<Vec<_>>(), expected);

    thread::scope(|scope| {
        for (index, pairs) in pairs.chunks(pairs.len().div_ceil(6)).enumerate() {
            scope.spawn(move || {
                let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("hands-{index}"));
                let mut session = Session::new(output.clone()).unwrap();
                for (one, other) in pairs {
                    move_both(&mut session, *one, *other)
                        .unwrap_or_else(|error| panic!("{} and {}: {error:?}", one.0, other.0));
                }
                drop(session);
                fs::remove_dir_all(output).unwrap();
            });
        }
    });
}

fn move_both(session: &mut Session, one: Slider, other: Slider) -> anyhow::Result<()> {
    // Below where any of them rests, with room to go either way.
    const START: f64 = 0.25;

    let controls = [one.0, other.0];
    for control in controls {
        let scale = control.scale().unwrap();
        session.slide(control, &Level::Amount(scale.amount(START), scale))?;
    }
    // Option goes down first and comes up before the rest, which leaves the thumb for space.
    let mut keys = [one, other];
    keys.sort_by_key(|(.., option)| !option);
    if keys[0].2 {
        session.key_down("alt")?;
    }
    for (_, key, option) in keys {
        if !option {
            session.key_up("alt")?;
        }
        session.key_down(key)?;
    }
    session.key_up("alt")?;

    let places = |session: &Session| {
        controls.map(|control| {
            let place = session.read(|view| control.fraction(view.snapshot()));
            place.unwrap().unwrap()
        })
    };
    let start = places(session);
    session.swipe((0.0, 60.0), 0.05, false, false)?;
    let up = places(session);
    session.swipe((60.0, 0.0), 0.05, false, false)?;
    let right = places(session);
    for (_, key, _) in keys {
        session.key_up(key)?;
    }

    let goes_across = controls.map(|control| control == Control::Crossfader);
    for index in 0..2 {
        let rose = up[index] > start[index] + 0.05;
        assert_eq!(rose, !goes_across[index], "{controls:?}, sliding up");
    }
    let [one, other] = [0, 1].map(|index| right[index] - up[index]);
    // The phones are on no deck, so have nothing to be apart from.
    let are_on_decks = controls.map(|control| matches!(control, Control::Deck(..))) == [true; 2];
    if are_on_decks {
        assert!(one * other < 0.0, "{controls:?} moved by {one}, {other}");
    } else {
        let moved = [one, other].map(|by| by > 0.05);
        assert_eq!(moved, goes_across, "{controls:?}, sliding right");
    }
    Ok(())
}

#[test]
fn no_two_things_share_a_key_and_none_has_two() {
    let alone = KEYMAP.map(|(key, action)| (None, key, action));
    let with = CHORDS.map(|(held, key, action)| (Some(held), key, action));
    let all = alone.into_iter().chain(with).collect::<Vec<_>>();
    for (index, (held, key, action)) in all.iter().enumerate() {
        for (other_held, other_key, other) in &all[index + 1..] {
            assert!(
                (held, key) != (other_held, other_key),
                "{key} does {action:?} and {other:?}"
            );
            // A loop has its length with option.
            let is_loop = held.is_none() && *other_held == Some("alt") && key == other_key;
            assert!(
                action != other || is_loop,
                "{action:?} has {key} and {other_key}"
            );
        }
    }
    let commands = ["q", "w"];
    assert!(
        CHORDS
            .iter()
            .all(|(held, key, _)| *held != "alt" || !commands.contains(key)),
        "option is beside command, which quits with q and closes the window with w"
    );
}

#[test]
fn any_two_keys_are_within_reach() {
    let keys = KEYMAP.map(|(key, _)| key);
    for one in keys {
        for other in keys.iter().filter(|other| **other != one) {
            // One finger, the little one, has both of these, and neither helps the other.
            if [one, other].iter().all(|key| ["tab", "`"].contains(key)) {
                continue;
            }
            assert!(can_hold(&[one, other]), "{one} and {other}");
        }
    }
    for (held, key, _) in CHORDS {
        assert!(can_hold(&[held, key]), "{held} and {key}");
        // As when it is flipped.
        let is_flipped = held == "alt";
        assert!(
            !is_flipped || can_hold(&["shift", held, key]),
            "shift, {held} and {key}"
        );
    }
}

#[test]
fn a_hand_has_only_so_many_fingers() {
    let possible: [&[&str]; 7] = [
        // Scratching on either deck, while cutting its fader.
        &["shift", "4", "r"],
        &["shift", "v", "f"],
        // Trading the bass while deck A's filter is held.
        &["e", "d", "t"],
        &["5", "b"],
        &["alt", "t", "g"],
        &["space", "q", "a"],
        &["q", "w", "e", "r"],
    ];
    for keys in possible {
        assert!(can_hold(keys), "{keys:?}");
    }
    let impossible: [&[&str]; 5] = [
        &["q", "w", "e", "r", "t"],
        &["space", "alt"],
        &["1", "q", "a", "z"],
        &["tab", "shift", "`"],
        &["7"],
    ];
    for keys in impossible {
        assert!(!can_hold(keys), "{keys:?}");
    }
}
