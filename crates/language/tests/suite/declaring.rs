//! A package that could be read in two ways, or not at all, is refused before any line is.

use crate::rig::{form, lab, mixing, thing};
use language::{
    Form, Grammar, Holds, Package,
    Place::{Left, Moment, Song},
};

fn refused(forms: Vec<Form>, names: &[&str]) -> String {
    let things = names
        .iter()
        .map(|name| thing(&[Moment], name, Holds::Switch, None));
    let package = Package {
        name: "odd",
        forms,
        things: things.collect(),
    };
    Grammar::new(mixing(), vec![package]).expect_err("it should be refused")
}

#[test]
fn two_ways_to_go_on_are_told_apart_by_their_next_word() {
    let of = |pattern, example| form(&[Moment], pattern, example);
    let mistakes = [
        // The same line, or a line that could be either.
        (
            vec![of("say TEXT", "say \"a\""), of("say TEXT", "say \"b\"")],
            "there twice",
        ),
        (
            vec![of("wait LENGTH", "wait 1 bar"), of("wait NUMBER", "wait 1")],
            "taken for another",
        ),
        (
            vec![of("say CONTROL", "say mood"), of("say mood", "say mood")],
            "taken for another",
        ),
        (
            vec![
                of("set CONTROL to VALUE", "set mood to on"),
                of("set CONTROL to off", "set mood to off"),
            ],
            "taken for another",
        ),
        (
            vec![of("on DECK", "on a"), of("on a", "on a")],
            "taken for another",
        ),
        // What cannot be read at all.
        (vec![of("say VALUE", "say on")], "no CONTROL has that VALUE"),
        (vec![of("say LOUDLY", "say x")], "neither a word nor a kind"),
        (vec![of("say TEXT, ... now", "say \"a\" now")], "comes last"),
        (
            vec![of("say.this", "say.this")],
            "neither a word nor a kind",
        ),
        (vec![of("say TEXT", "say it")], "not an example"),
        (vec![of("wait LENGTH", "wait 4 beats")], "not an example"),
        // Names are the language's to introduce, and to look up.
        (vec![of("call NAME", "call it")], "only the language itself"),
    ];
    for (forms, expected) in mistakes {
        let pattern = forms[0].pattern;
        let problem = refused(forms, &["mood"]);
        assert!(problem.contains(expected), "{pattern}: {problem}");
    }
}

#[test]
fn a_word_that_nothing_leads_to_is_refused() {
    let one = |name, places, pattern, example| Package {
        name,
        forms: vec![form(places, pattern, example)],
        things: Vec::new(),
    };
    let cases = [
        // Only mixing is about a song.
        (mixing(), one("odd", &[Song], "shine", "shine")),
        // It has no name to go after at the left, and the language has its own words under a moment.
        (one("mixing", &[Left], "shine", "shine"), lab()),
        (
            one("mixing", &[Moment], "every LENGTH", "every 1 bar"),
            lab(),
        ),
    ];
    for (mixing, other) in cases {
        let problem = Grammar::new(mixing, vec![other]).unwrap_err();
        assert!(problem.contains("nothing leads to"), "{problem}");
    }
}

#[test]
fn the_name_of_a_thing_is_not_how_another_starts() {
    let forms = || vec![form(&[Moment], "see CONTROL", "see mood")];
    assert!(refused(forms(), &["mood", "mood of all"]).contains("is how"));
    assert!(refused(forms(), &["mood", "mood"]).contains("is how"));
    assert!(refused(forms(), &["mood", "deck.a"]).contains("cannot be in the name"));
    let again = Grammar::new(mixing(), vec![lab(), lab()]).unwrap_err();
    assert!(again.contains("two packages are called lab"), "{again}");
}
