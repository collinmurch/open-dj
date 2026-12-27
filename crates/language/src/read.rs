//! What each line says, and the names in it, from the top to the bottom.

mod moments;
mod say;

use crate::{
    Error, Grammar, Line, Place, Song,
    grammar::STRUCTURE,
    names::Names,
    plan, structure,
    tree::{Node, Word, tree},
    value::Value,
};
use moments::Under;
use say::dotted;
use std::ops::Range;

/// A text that has been read.
#[derive(Debug)]
pub struct Mix {
    pub songs: Vec<Song>,
    /// Everything that happens, one after another.
    pub lines: Vec<Line>,
    /// What some parts of each line of the text are.
    pub shades: Vec<Vec<(Range<usize>, Shade)>>,
}

/// What a part of the text is, for showing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// Of the grammar, which says nothing by itself.
    Word,
    /// A song on this deck.
    Song(usize),
    /// A heading, in its quotes.
    Title,
    Note,
}

/// One line that a package declared.
#[derive(Clone, Debug, PartialEq)]
pub struct Say {
    pub row: usize,
    /// What the package calls itself, whatever it is called here.
    pub package: &'static str,
    /// The song it is about.
    pub song: Option<usize>,
    /// As it was declared.
    pub pattern: &'static str,
    /// What stands where the pattern has something in capitals. A `MARK` is the `Time` it is at.
    pub values: Vec<Value>,
}

/// Something at the left, with what is under it.
#[derive(Debug)]
pub(crate) enum Block {
    Prepare(usize, Vec<Say>),
    /// When a song gets to a place, or the start of the mix.
    At(usize, Option<(usize, f64)>, Body),
    Own(Say, Vec<Say>),
}

/// What happens from a moment on.
#[derive(Debug, Default)]
pub(crate) struct Body {
    pub(crate) says: Vec<Say>,
    pub(crate) beats: Vec<Later>,
    pub(crate) rounds: Vec<Rounds>,
    pub(crate) after: Vec<Later>,
}

#[derive(Debug)]
pub(crate) struct Later {
    pub(crate) row: usize,
    /// How many beats after the moment it is under.
    pub(crate) beats: f64,
    pub(crate) body: Body,
}

#[derive(Debug)]
pub(crate) struct Rounds {
    pub(crate) row: usize,
    /// How long each is, in beats.
    pub(crate) length: f64,
    pub(crate) count: usize,
    pub(crate) body: Body,
}

struct Reader<'a> {
    text: &'a str,
    grammar: &'a Grammar,
    names: Names,
    shades: Vec<Vec<(Range<usize>, Shade)>>,
    /// The row where the mix starts.
    start: Option<usize>,
}

impl Mix {
    pub fn read(text: &str, grammar: &Grammar) -> Result<Self, Error> {
        let nodes = tree(text)?;
        let mut reader = Reader {
            text,
            grammar,
            names: Names::default(),
            shades: text.lines().map(notes).collect(),
            start: None,
        };
        let mut blocks = Vec::new();
        for (at, node) in nodes.iter().enumerate() {
            let is_import = |node: &Node<'_>| node.words[0].text == "import";
            if is_import(node) && !nodes[..at].iter().all(is_import) {
                return Err(reader.wrong(node, "imports come before all else"));
            }
            blocks.extend(reader.left(node)?);
        }
        let songs = reader.names.songs;
        let lines = plan::plan(&blocks, &songs, grammar)
            .map_err(|(row, problem)| Error::new(text, row, problem))?;
        Ok(Self {
            songs,
            lines,
            shades: reader.shades,
        })
    }
}

/// Whatever is written after the words of a line.
fn notes(line: &str) -> Vec<(Range<usize>, Shade)> {
    let words = crate::tree::words(line).unwrap_or_default();
    let end = words.last().map_or(0, |word| word.range.end);
    let start = line[end..].find('#').map(|start| end + start);
    start
        .map(|start| (start..line.len(), Shade::Note))
        .into_iter()
        .collect()
}

fn texts<'a>(words: &[Word<'a>]) -> Vec<&'a str> {
    words.iter().map(|word| word.text).collect()
}

impl Reader<'_> {
    fn wrong(&self, node: &Node<'_>, problem: impl Into<String>) -> Error {
        Error::new(self.text, node.row, problem)
    }

    fn nothing_under(&self, node: &Node<'_>) -> Result<(), Error> {
        match node.under.first() {
            Some(under) => Err(self.wrong(under, "nothing goes under the line before it")),
            None => Ok(()),
        }
    }

    fn something_under(&self, node: &Node<'_>, what: &str) -> Result<(), Error> {
        let is_empty = node.under.is_empty();
        let problem = || self.wrong(node, format!("{what} goes under it, indented"));
        (!is_empty).then_some(()).ok_or_else(problem)
    }

    /// Something at the left.
    fn left(&mut self, node: &Node<'_>) -> Result<Option<Block>, Error> {
        if dotted(node).is_some() {
            let say = self.say(node, Place::Left, None)?;
            return self.own_block(node, say).map(Some);
        }
        let sentence = self.structure(node, Place::Left)?;
        match (sentence.pattern, sentence.values.as_slice()) {
            (structure::IMPORT, [Value::Name(package)]) => self.import(node, package, None)?,
            (structure::IMPORT_AS, [Value::Name(package), Value::Name(name)]) => {
                self.import(node, package, Some(name))?;
            }
            (structure::SECTION, [Value::Text(title)]) => {
                self.nothing_under(node)?;
                if title.is_empty() {
                    return Err(self.wrong(node, "a section has a title"));
                }
                self.shades[node.row] = vec![(node.words[1].range.clone(), Shade::Title)];
            }
            (structure::PREPARE, [Value::Text(title), Value::Name(name), Value::Deck(deck)]) => {
                return self.prepare(node, title, name, *deck).map(Some);
            }
            (structure::START, []) => {
                if let Some(row) = self.start {
                    let problem = format!("the mix starts on line {} already", row + 1);
                    return Err(self.wrong(node, problem));
                }
                self.start = Some(node.row);
                let body = self.body(node, Under::At)?;
                return Ok(Some(Block::At(node.row, None, body)));
            }
            (structure::AT, [Value::Mark(song, mark)]) => {
                if self.start.is_none() {
                    return Err(self.wrong(node, "the first moment of a mix is `at start`"));
                }
                let place = self.names.place(song, mark);
                let place = place.map_err(|problem| self.wrong(node, problem))?;
                self.shade_song(node, 1, place.0);
                let body = self.body(node, Under::At)?;
                return Ok(Some(Block::At(node.row, Some(place), body)));
            }
            _ => unreachable!("{} is not at the left", sentence.pattern),
        }
        Ok(None)
    }

    fn import(&mut self, node: &Node<'_>, package: &str, name: Option<&str>) -> Result<(), Error> {
        self.nothing_under(node)?;
        let found = match self.grammar.package(package) {
            Some(_) if name == Some(package) => Err(format!("it is written: import {package}")),
            Some(found) => self.names.import(found, name.unwrap_or(package), node.row),
            None => {
                let all = self.grammar.package_names().join(", ");
                let only = if all.is_empty() { "" } else { ", only " };
                Err(format!(
                    "there is no package called {package} here{only}{all}"
                ))
            }
        };
        found.map_err(|problem| self.wrong(node, problem))
    }

    fn prepare(
        &mut self,
        node: &Node<'_>,
        title: &str,
        name: &str,
        deck: usize,
    ) -> Result<Block, Error> {
        if title.is_empty() {
            return Err(self.wrong(node, "a song has a title"));
        }
        let song = Song {
            name: name.to_owned(),
            title: title.to_owned(),
            deck,
            row: node.row,
            marks: Vec::new(),
        };
        let song = self.names.prepare(song);
        let song = song.map_err(|problem| self.wrong(node, problem))?;
        self.shade_song(node, 1, song);
        self.shade_song(node, 3, song);
        let mut settings = Vec::new();
        for under in &node.under {
            self.nothing_under(under)?;
            let words = texts(&under.words);
            if self.grammar.starts(STRUCTURE, Place::Setting, &words) {
                let sentence = self.structure(under, Place::Setting)?;
                let [Value::Time(time), Value::Name(mark)] = &sentence.values[..] else {
                    unreachable!("only marks are settings")
                };
                let marked = self.names.mark(song, mark, *time);
                marked.map_err(|problem| self.wrong(under, problem))?;
                continue;
            }
            settings.push(self.say(under, Place::Setting, Some(song))?);
        }
        Ok(Block::Prepare(song, settings))
    }

    /// What a package has at the left, and the lines under it, which are all its own.
    fn own_block(&mut self, node: &Node<'_>, say: Say) -> Result<Block, Error> {
        self.something_under(node, "what is in it")?;
        let Some(package) = self.grammar.package(say.package) else {
            unreachable!("it has just said something")
        };
        let mut says = Vec::new();
        for under in &node.under {
            self.nothing_under(under)?;
            says.push(self.say_of(under, package, Place::Block, None, None)?);
        }
        Ok(Block::Own(say, says))
    }
}
