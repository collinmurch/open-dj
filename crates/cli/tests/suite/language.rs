//! What the README of the language says of it is so.

use app::Mix;
use cli::e2e;

const README: &str = include_str!("../../../language/README.md");

/// The blocks of code in one language.
fn blocks(of: &str) -> Vec<&'static str> {
    let blocks = README.split("```").skip(1).step_by(2);
    blocks.filter_map(|block| block.strip_prefix(of)).collect()
}

#[test]
fn its_examples_are_mixes() {
    let mixes = blocks("dj\n");
    assert!(!mixes.is_empty());
    for mix in mixes {
        Mix::parse_with(mix, &e2e::grammar().unwrap())
            .unwrap_or_else(|error| panic!("crates/language/README.md: {error}\n{mix}"));
    }
}

#[test]
fn its_code_is_from_a_package() {
    let package = include_str!("../../src/e2e.rs");
    for line in blocks("rust\n").iter().flat_map(|code| code.lines()) {
        assert!(package.contains(line), "e2e.rs no longer has: {line}");
    }
}

/// So that nothing is built in without its reasons being looked at again.
#[test]
fn it_names_all_that_is_built_in() {
    let help = e2e::grammar().unwrap().help();
    let named = README.split("Only what says who and when is built in:");
    let named = named.last().unwrap().split("\n\n").next().unwrap();
    let mut is_built_in = false;
    let mut count = 0;
    for line in help.lines() {
        if !line.starts_with(' ') {
            is_built_in = line.starts_with("language,");
        } else if is_built_in && !line.starts_with("   ") {
            count += 1;
            let word = line.split_whitespace().next().unwrap();
            assert!(
                named.contains(&format!("`{word}")),
                "crates/language/README.md does not say that `{word}` is built in. Say so there, and \
                 see whether its principles still hold"
            );
        }
    }
    assert!(count > 0, "help no longer says what is built in");
}
