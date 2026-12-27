//! The language's own words: what there is, and when things happen. They are declared like those of any
//! package, but only `read` knows what goes under them.

use crate::package::{Form, Moves, Package, Place};

pub(crate) const IMPORT: &str = "import NAME";
pub(crate) const IMPORT_AS: &str = "import NAME as NAME";
pub(crate) const SECTION: &str = "section TEXT";
pub(crate) const PREPARE: &str = "prepare TEXT as NAME on deck DECK";
pub(crate) const MARK: &str = "mark TIME as NAME";
pub(crate) const START: &str = "at start";
pub(crate) const AT: &str = "at SONG.MARK";
pub(crate) const BEAT: &str = "on beat NUMBER";
pub(crate) const EVERY: &str = "every LENGTH for LENGTH";
pub(crate) const AFTER: &str = "after LENGTH";

pub(crate) fn package() -> Package {
    let form = |place: &'static [Place], pattern, example, about| Form {
        moves: Moves::Nothing,
        places: place,
        pattern,
        about,
        example,
    };
    let (left, setting, moment) = (&[Place::Left], &[Place::Setting], &[Place::Moment]);
    Package {
        name: "language",
        forms: vec![
            form(
                left,
                IMPORT,
                "import e2e",
                "have the words of a package, which are written after its name and a dot, or by \
                 themselves in a block of its own. Imports come before all else",
            ),
            form(
                left,
                IMPORT_AS,
                "import e2e as test",
                "the same, by another name",
            ),
            form(left, SECTION, "section \"Trade the bass\"", "a heading"),
            form(
                left,
                PREPARE,
                "prepare \"Future Avenue\" as future on deck a",
                "put a song on a deck; part of its title will do. Everything is at rest, and it \
                 follows the tempo of the mix. Under it is what should be otherwise, and its marks",
            ),
            form(
                setting,
                MARK,
                "mark 2:43.7 as drop",
                "name the beat nearest that time in the song",
            ),
            form(left, START, "at start", "when the mix starts"),
            form(
                left,
                AT,
                "at somebody.drop",
                "when a song gets to one of its marks, and all that is under the moment before is \
                 over. Under it is what happens then, all together, and after that",
            ),
            form(
                moment,
                BEAT,
                "on beat 3",
                "that beat, counting from 1 on the line that this is under; 1.5 is half a beat \
                 after the first",
            ),
            form(
                moment,
                EVERY,
                "every 2 bars for 16 bars",
                "from the moment that this is under, round after round of what is under it, while \
                 the rest goes on",
            ),
            form(
                moment,
                AFTER,
                "after 16 bars",
                "whole bars after the `at` that this is under",
            ),
        ],
        things: Vec::new(),
    }
}
