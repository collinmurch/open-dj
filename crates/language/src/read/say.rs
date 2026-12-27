//! What one line says: which words it has, and what the names in it are of.

use super::{Reader, Say, Shade, texts};
use crate::{
    Error, Place, Song,
    grammar::{MIXING, STRUCTURE, Sentence},
    names::Named,
    tree::Node,
    value::Value,
};
use std::ops::Range;

impl Reader<'_> {
    /// A line of the language's own.
    pub(super) fn structure(&mut self, node: &Node<'_>, place: Place) -> Result<Sentence, Error> {
        let words = texts(&node.words);
        let sentence = self.grammar.read(STRUCTURE, place, &words);
        let sentence = sentence.map_err(|problem| {
            let is_known = self.grammar.starts(STRUCTURE, place, &words);
            let elsewhere = (!is_known).then(|| self.elsewhere(&words, place));
            self.wrong(node, elsewhere.flatten().unwrap_or(problem))
        })?;
        for at in &sentence.fixed {
            self.shade(node, node.words[*at].range.clone(), Shade::Word);
        }
        Ok(sentence)
    }

    /// A line of the package that it names, or else about the mix. `song` is the one that it is under.
    pub(super) fn say(
        &mut self,
        node: &Node<'_>,
        place: Place,
        song: Option<usize>,
    ) -> Result<Say, Error> {
        let Some((name, rest)) = dotted(node) else {
            return self.say_of(node, MIXING, place, song, None);
        };
        if name.is_empty() {
            return Err(self.wrong(node, "a name goes before the dot"));
        }
        let named = self.names.find(name);
        match named.map_err(|problem| self.wrong(node, problem))? {
            _ if rest.is_empty() => Err(self.wrong(node, "something goes after the dot")),
            Named::Package(package) => self.say_of(node, package, place, song, Some(name)),
            Named::Song(song) if place == Place::Moment => {
                self.say_of(node, MIXING, Place::Song, Some(song), Some(name))
            }
            Named::Song(_) if place == Place::Setting => Err(self.wrong(
                node,
                "what is under `prepare` is of that song, without its name",
            )),
            Named::Song(_) => {
                Err(self.wrong(node, "a move goes under a moment, such as `at start`"))
            }
        }
    }

    /// A line of a package, which has its name before it unless it is in a block of its own.
    pub(super) fn say_of(
        &mut self,
        node: &Node<'_>,
        package: usize,
        place: Place,
        song: Option<usize>,
        name: Option<&str>,
    ) -> Result<Say, Error> {
        let mut words = texts(&node.words);
        if let (Some(name), Some(word)) = (name, words.first_mut()) {
            *word = &word[name.len() + 1..];
        }
        let sentence = self.grammar.read(package, place, &words);
        let sentence = sentence.map_err(|problem| {
            let is_known = self.grammar.starts(package, place, &words);
            let is_named = dotted(node).is_some();
            let problem = match self.elsewhere(&words, place).filter(|_| !is_known) {
                Some(elsewhere) if package == MIXING => elsewhere,
                elsewhere if place == Place::Block && (elsewhere.is_some() || is_named) => {
                    let package = self.grammar.packages()[package].name;
                    format!("only what {package} has goes in its block")
                }
                _ => problem,
            };
            // An example is of something with this name.
            let name = name.map_or_else(String::new, |name| format!("{name}."));
            let problem = ["such as: ", "it is written: "]
                .iter()
                .fold(problem, |problem, before| {
                    problem.replacen(before, &format!("{before}{name}"), 1)
                });
            self.wrong(node, problem)
        })?;
        if let Some(name) = name {
            let start = node.words[0].range.start;
            let shade = song.map_or(Shade::Word, |song| Shade::Song(self.names.songs[song].deck));
            self.shade(node, start..start + name.len(), shade);
        }
        // The first word and the last may well say something.
        let last = words.len() - 1;
        for at in sentence
            .fixed
            .into_iter()
            .filter(|at| (1..last).contains(at))
        {
            self.shade(node, node.words[at].range.clone(), Shade::Word);
        }
        let mut say = Say {
            row: node.row,
            package: self.grammar.packages()[package].name,
            song,
            pattern: sentence.pattern,
            values: sentence.values,
            moves: sentence.moves,
        };
        self.find_marks(&mut say)
            .map_err(|problem| self.wrong(node, problem))?;
        Ok(say)
    }

    /// Finds the marks that a line names.
    fn find_marks(&self, say: &mut Say) -> Result<(), String> {
        for value in &mut say.values {
            match (&*value, say.song) {
                (Value::Name(mark), Some(song)) => {
                    *value = Value::Time(self.names.time_of(song, mark)?);
                }
                (Value::Mark(song, mark), _) => {
                    self.names.place(song, mark)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Where a line would go that cannot go `here`, if the language or its mixing has it at all.
    fn elsewhere(&self, words: &[&str], here: Place) -> Option<String> {
        let word = words[0];
        let known = |place| {
            let starts = |package| self.grammar.starts(package, place, words);
            place != here && (starts(STRUCTURE) || starts(MIXING))
        };
        let under_moment = || format!("`{word}` goes under a moment, such as `at start`");
        if known(Place::Left) {
            Some(format!("`{word}` goes at the left"))
        } else if known(Place::Moment) {
            Some(match here {
                Place::Song => format!("`{word}` is of the whole mix, and has no name before it"),
                _ => under_moment(),
            })
        } else if known(Place::Song) {
            Some(match here {
                Place::Setting => under_moment(),
                _ => format!(
                    "`{word}` is of a song, and goes under a moment with its name before it, such \
                     as: somebody.{}",
                    self.grammar.example(MIXING, Place::Song, words)
                ),
            })
        } else {
            known(Place::Setting).then(|| format!("`{word}` goes under `prepare`"))
        }
    }

    fn shade(&mut self, node: &Node<'_>, range: Range<usize>, shade: Shade) {
        self.shades[node.row].push((range, shade));
    }

    /// Shows that a word is about a song: its title, its name, or something that starts with that.
    pub(super) fn shade_song(&mut self, node: &Node<'_>, word: usize, song: usize) {
        let word = &node.words[word];
        let Song { name, deck, .. } = &self.names.songs[song];
        let (start, deck) = (word.range.start, *deck);
        let end = match word.text.starts_with(name.as_str()) {
            true => start + name.len(),
            false => word.range.end,
        };
        self.shade(node, start..end, Shade::Song(deck));
    }
}

/// The name that a line starts with, and what is after its dot.
pub(super) fn dotted<'a>(node: &Node<'a>) -> Option<(&'a str, &'a str)> {
    let first = node.words[0].text;
    first.split_once('.').filter(|_| !first.starts_with('"'))
}
