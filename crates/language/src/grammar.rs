//! Which words may follow each other, from what has been declared. `reading` takes a line one word at a
//! time and never goes back, as `check` has seen to it that there is only ever one way to go on.

mod check;
mod reading;

use crate::{
    package::{Moves, Package, Place, Thing},
    structure,
    value::Value,
};

/// The language's own words, and those that need no name before them, as they are about the mix itself.
pub(crate) const STRUCTURE: usize = 0;
pub(crate) const MIXING: usize = 1;

/// Everything that can be written.
#[derive(Debug)]
pub struct Grammar {
    packages: Vec<Package>,
    /// The pattern of each form of each package, in parts.
    parts: Vec<Vec<Vec<Part>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Word(&'static str),
    One(Kind),
    Several(Kind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Length,
    Duration,
    Time,
    Number,
    Text,
    Deck,
    Name,
    Mark,
    SongMark,
    Control,
    Level,
}

const KINDS: [(&str, Kind, &str); 11] = [
    ("LENGTH", Kind::Length, "a length"),
    ("DURATION", Kind::Duration, "a length"),
    ("TIME", Kind::Time, "a time"),
    ("NUMBER", Kind::Number, "a number"),
    ("TEXT", Kind::Text, "something in quotes"),
    ("DECK", Kind::Deck, "a or b"),
    ("NAME", Kind::Name, "a name"),
    ("MARK", Kind::Mark, "the name of a mark"),
    (
        "SONG.MARK",
        Kind::SongMark,
        "a song and its mark, such as somebody.drop",
    ),
    ("CONTROL", Kind::Control, "a control"),
    ("VALUE", Kind::Level, "a value"),
];

/// What a line says, as far as its words go. The names in it may not be of anything.
#[derive(Debug)]
pub(crate) struct Sentence {
    pub(crate) pattern: &'static str,
    pub(crate) moves: Moves,
    pub(crate) values: Vec<Value>,
    /// Which of its words are of the pattern.
    pub(crate) fixed: Vec<usize>,
}

fn parts(pattern: &'static str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut words = pattern.split(' ').peekable();
    while let Some(word) = words.next() {
        let is_several = word.ends_with(',');
        let name = word.trim_end_matches(',');
        if let Some((_, kind, _)) = KINDS.iter().find(|(kind, ..)| *kind == name) {
            parts.push(match is_several {
                true if words.next() == Some("...") && words.peek().is_none() => {
                    Part::Several(*kind)
                }
                true => return Err("`, ...` comes last".into()),
                false => Part::One(*kind),
            });
        } else if is_word(word) {
            parts.push(Part::Word(word));
        } else {
            return Err(format!("`{word}` is neither a word nor a kind of value"));
        }
    }
    Ok(parts)
}

/// Whether it could be of a pattern, or the name of a thing. A dot is only ever after a name.
fn is_word(word: &str) -> bool {
    let is_letters = word.bytes().all(|byte| byte.is_ascii_lowercase());
    !word.is_empty() && (is_letters || ["==", "!=", "<", ">"].contains(&word))
}

impl Grammar {
    /// `mixing` is what needs no name before it. The others are there once they are imported.
    ///
    /// Fails if anything could be read in two ways, or not at all.
    pub fn new(mixing: Package, others: Vec<Package>) -> Result<Self, String> {
        let mut packages = vec![structure::package(), mixing];
        packages.extend(others);
        let read = |package: &Package| {
            let forms = package.forms.iter().map(|form| {
                parts(form.pattern)
                    .map_err(|problem| format!("{}: {}: {problem}", package.name, form.pattern))
            });
            forms.collect::<Result<Vec<_>, _>>()
        };
        let parts = packages.iter().map(read).collect::<Result<Vec<_>, _>>()?;
        let grammar = Self { packages, parts };
        grammar.check()?;
        Ok(grammar)
    }

    pub(crate) fn package(&self, name: &str) -> Option<usize> {
        let mut names = self.packages.iter().map(|package| package.name);
        names.position(|own| own == name).filter(|at| *at > MIXING)
    }

    /// Those that can be imported.
    pub(crate) fn package_names(&self) -> Vec<&'static str> {
        let packages = self.packages[MIXING + 1..].iter();
        packages.map(|package| package.name).collect()
    }

    pub fn packages(&self) -> &[Package] {
        &self.packages
    }

    /// The forms that go somewhere, by where they are in their package.
    fn forms(&self, package: usize, place: Place) -> Vec<usize> {
        let forms = self.packages[package].forms.iter().enumerate();
        let forms = forms.filter(|(_, form)| form.places.contains(&place));
        forms.map(|(at, _)| at).collect()
    }

    fn things(&self, package: usize, place: Place) -> impl Iterator<Item = &Thing> {
        let things = self.packages[package].things.iter();
        things.filter(move |thing| thing.places.contains(&place))
    }

    pub(crate) fn thing(&self, package: usize, place: Place, name: &str) -> Option<&Thing> {
        let mut things = self.things(package, place);
        things.find(|thing| thing.name == name)
    }

    /// Whether a line here can start like this.
    pub(crate) fn starts(&self, package: usize, place: Place, words: &[&str]) -> bool {
        let forms = self.forms(package, place);
        let mut firsts = forms.iter().map(|form| self.parts[package][*form][0]);
        firsts.any(|first| match first {
            Part::Word(word) => words.first() == Some(&word),
            Part::One(Kind::Control) => self.control(package, place, words).is_some(),
            _ => false,
        })
    }

    /// Something that could be written there and starts like this, or else anything that could.
    pub(crate) fn example(&self, package: usize, place: Place, words: &[&str]) -> &'static str {
        let forms = &self.packages[package].forms;
        let here = self.forms(package, place);
        let alike =
            |form: &&usize| forms[**form].pattern.split(' ').next() == words.first().copied();
        let is_control = |form: &&usize| forms[**form].pattern.starts_with("CONTROL");
        let alike = here.iter().find(alike);
        let form = alike.or_else(|| here.iter().find(is_control));
        form.or(here.first())
            .map_or("", |form| forms[*form].example)
    }

    /// The thing that these words begin with the name of, that name, and how many of them it is.
    fn control(
        &self,
        package: usize,
        place: Place,
        words: &[&str],
    ) -> Option<(&Thing, String, usize)> {
        self.things(package, place).find_map(|thing| {
            let mut name = Vec::new();
            for (at, own) in thing.name.split(' ').enumerate() {
                let word = *words.get(at)?;
                match own {
                    "N" => name.push(word.parse::<u32>().ok()?.to_string()),
                    _ if own == word => name.push(own.to_owned()),
                    _ => return None,
                }
            }
            Some((thing, name.join(" "), name.len()))
        })
    }
}

fn of_kind(part: Part) -> Option<(Kind, Part)> {
    match part {
        Part::Word(_) => None,
        Part::One(kind) | Part::Several(kind) => Some((kind, part)),
    }
}

pub(crate) fn checked_name(name: &str) -> Result<String, String> {
    let is_plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_';
    let is_name =
        name.starts_with(|first: char| first.is_ascii_lowercase()) && name.bytes().all(is_plain);
    is_name.then(|| name.to_owned()).ok_or_else(|| {
        format!("{name} cannot be a name, which is a small letter, then more, digits and _")
    })
}
