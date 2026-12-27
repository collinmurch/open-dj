//! The language that mixes are written in, and what packages add to it.
//!
//! Text is read in stages, each knowing only what it needs to:
//! - `tree`: lines, their words, and what is indented under what. It knows no words.
//! - `grammar`: which words may follow each other. It knows only what has been declared, by a
//!   `Package` or as the language's own `structure`.
//! - `read`: what each line says, and the names in it. A name is there from the line that introduces it.
//! - `plan`: when everything happens, one after another. A `Mix` is all of it.
//!
//! What a word does is up to whoever declared it, who is given a `Say` for each time that it is written.

mod error;
mod grammar;
mod help;
mod mix;
mod names;
mod package;
mod plan;
mod read;
mod structure;
mod tree;
mod value;

pub use error::Error;
pub use grammar::Grammar;
pub use mix::Mix;
pub use names::Song;
pub use package::{Form, Holds, Moves, Package, Place, Scale, Thing};
pub use plan::{Does, Line};
pub use read::{Say, Shade};
pub use value::{Level, Value};
