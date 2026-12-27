//! Everything that can be written, for people to read.

use crate::{Grammar, Holds, Package, Place};
use std::fmt::Write as _;

const PLACES: [(Place, &str); 5] = [
    (Place::Left, "at the left"),
    (Place::Setting, "under `prepare`"),
    (Place::Moment, "under a moment"),
    (
        Place::Song,
        "under a moment, after the name of a song and a dot",
    ),
    (Place::Block, "in a block of its own"),
];
/// How far in what is said of a line starts, and where that ends.
const INDENT: usize = 34;
const WIDTH: usize = 100;

impl Grammar {
    /// Every line there is, by its package and where it goes, and then all that a `CONTROL` can be.
    pub fn help(&self) -> String {
        let mut help = String::new();
        for package in self.packages() {
            for (place, called) in PLACES {
                let forms = package
                    .forms
                    .iter()
                    .filter(|form| form.places.contains(&place));
                let mut forms = forms.peekable();
                if forms.peek().is_some() {
                    let _ = writeln!(help, "{}, {called}:", package.name);
                }
                for form in forms {
                    write_beside(&mut help, form.pattern, form.about, form.example);
                }
            }
            write_things(&mut help, package);
            help.push('\n');
        }
        help.truncate(help.trim_end().len());
        help
    }
}

fn write_beside(help: &mut String, pattern: &str, about: &str, example: &str) {
    let such_as = match example == pattern {
        true => String::new(),
        false => format!(", such as: {example}"),
    };
    let mut line = format!("  {pattern}");
    for word in format!("{about}{such_as}").split(' ') {
        let is_first = line.len() < INDENT || line.trim_start() == pattern;
        if is_first && line.len() >= INDENT || line.len() + word.len() > WIDTH {
            let _ = writeln!(help, "{}", line.trim_end());
            line = String::new();
        }
        if line.len() < INDENT {
            line = format!("{line:INDENT$}");
        }
        line.push_str(word);
        line.push(' ');
    }
    let _ = writeln!(help, "{}", line.trim_end());
}

fn write_things(help: &mut String, package: &Package) {
    if package.things.is_empty() {
        return;
    }
    let _ = writeln!(
        help,
        "{}, for CONTROL, and what is its VALUE:",
        package.name
    );
    for thing in &package.things {
        let holds = match thing.holds {
            Holds::Nothing => String::new(),
            Holds::Amount(scale) => scale.describe(),
            Holds::Switch => "on, or off".into(),
            Holds::Length => "off, or a length".into(),
            Holds::Time => "a time".into(),
            Holds::Text => "something in quotes".into(),
        };
        let line = format!("  {:INDENT$}{holds}", thing.name);
        let _ = writeln!(help, "{}", line.trim_end());
    }
}
