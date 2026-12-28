//! The language that mixes are written in, and what packages add to it.
//!
//! Text is read in stages, each knowing only what it needs:
//! - `tree`: lines, words and indentation.
//! - `grammar`: which words may follow each other, as declared by a `Package` or the language's own
//!   `structure`.
//! - `read`: what each line says, and its names. A name exists from the line that introduces it.
//! - `plan`: when everything happens, in order. The result is a `Mix`.
//!
//! Whoever declared a word decides what it does, and gets a `Say` for each use.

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
