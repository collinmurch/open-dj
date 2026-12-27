//! Reads a line by the forms that it could have, of which each word leaves fewer.

use super::{Grammar, KINDS, Kind, Part, Sentence, checked_name, of_kind};
use crate::{
    package::{Place, Thing},
    value::{self, Value},
};

/// A mistake is hard to find among more names than this.
const MOST_NAMED: usize = 20;

/// A line, as far as it has been read.
struct Reading<'a> {
    grammar: &'a Grammar,
    package: usize,
    place: Place,
    words: &'a [&'a str],
    /// How many of those have been read.
    at: usize,
    /// How many parts of a pattern they were.
    step: usize,
    /// The forms that it may still have.
    forms: Vec<usize>,
    values: Vec<Value>,
    fixed: Vec<usize>,
    /// What was read, as it would be written.
    written: String,
    /// The control that was named last.
    thing: Option<&'a Thing>,
}

impl Grammar {
    /// Reads a line, or what is left of it after a name and a dot.
    pub(crate) fn read(
        &self,
        package: usize,
        place: Place,
        words: &[&str],
    ) -> Result<Sentence, String> {
        let mut reading = Reading {
            grammar: self,
            package,
            place,
            words,
            at: 0,
            step: 0,
            forms: self.forms(package, place),
            values: Vec::new(),
            fixed: Vec::new(),
            written: String::new(),
            thing: None,
        };
        while reading.at < words.len() {
            reading.go_on()?;
        }
        reading.finish()
    }
}

impl Reading<'_> {
    /// Reads the next part of whichever forms go on with what is there.
    fn go_on(&mut self) -> Result<(), String> {
        let word = self.words[self.at];
        let nexts = self.nexts();
        let own = |part: &&Part| matches!(part, Part::Word(own) if *own == word);
        let part = if let Some(part) = nexts.iter().find(own) {
            self.fixed.push(self.at);
            self.at += 1;
            self.write(word);
            *part
        } else {
            let value = nexts.iter().find_map(|part| of_kind(*part));
            let (kind, part) = value.ok_or_else(|| self.unexpected())?;
            self.values(kind, matches!(part, Part::Several(_)))?;
            part
        };
        let step = self.step;
        let parts = &self.grammar.parts[self.package];
        self.forms
            .retain(|form| parts[*form].get(step) == Some(&part));
        self.step += 1;
        Ok(())
    }

    /// There are no more words, so one of the forms has to be over.
    fn finish(self) -> Result<Sentence, String> {
        let parts = &self.grammar.parts[self.package];
        let mut forms = self.forms.iter();
        let Some(form) = forms.find(|form| parts[**form].len() == self.step) else {
            let (expected, such_as) = (self.expected(), self.such_as());
            return Err(format!("it goes on with {expected}{such_as}"));
        };
        // There is one way to write everything, which is how what it means is written.
        let is_so = self.written == joined(self.words);
        let form = &self.grammar.packages[self.package].forms[*form];
        let sentence = Sentence {
            pattern: form.pattern,
            moves: form.moves,
            values: self.values,
            fixed: self.fixed,
        };
        let written = self.written;
        is_so
            .then_some(sentence)
            .ok_or_else(|| format!("it is written: {written}"))
    }

    /// What may come next, each once.
    fn nexts(&self) -> Vec<Part> {
        let parts = &self.grammar.parts[self.package];
        let mut nexts = Vec::new();
        for part in self
            .forms
            .iter()
            .filter_map(|form| parts[*form].get(self.step))
        {
            if !nexts.contains(part) {
                nexts.push(*part);
            }
        }
        nexts
    }

    /// One value, or several with commas between them.
    fn values(&mut self, kind: Kind, may_be_several: bool) -> Result<(), String> {
        loop {
            let (value, used) = self.value(kind)?;
            self.write(&value.to_string());
            self.values.push(value);
            self.at += used;
            if !may_be_several || self.at == self.words.len() {
                return Ok(());
            }
            if self.words[self.at] != "," {
                return Err("a comma goes between one and the next".into());
            }
            self.at += 1;
            self.write(",");
        }
    }

    /// The value that is next, and how many words it is.
    fn value(&mut self, kind: Kind) -> Result<(Value, usize), String> {
        let left = &self.words[self.at..];
        let word = left.first().copied().unwrap_or_default();
        Ok(match kind {
            Kind::Length => value::duration(left, false)?,
            Kind::Duration => value::duration(left, true)?,
            Kind::Time => (Value::Time(value::time(word)?), 1),
            Kind::Number => {
                let number = value::number(word);
                (Value::Number(number.ok_or_else(|| self.unexpected())?), 1)
            }
            Kind::Text => (Value::Text(value::text(word, "this")?), 1),
            Kind::Deck => (Value::Deck(value::deck(word)?), 1),
            Kind::Name | Kind::Mark => (Value::Name(checked_name(word)?), 1),
            Kind::SongMark => {
                let (song, mark) = word.split_once('.').ok_or_else(|| self.unexpected())?;
                (Value::Mark(checked_name(song)?, checked_name(mark)?), 1)
            }
            Kind::Control => {
                let control = self.grammar.control(self.package, self.place, left);
                let (thing, name, used) = control.ok_or_else(|| self.unexpected())?;
                self.thing = Some(thing);
                (Value::Control(name), used)
            }
            Kind::Level => {
                let thing = self.thing.expect("a control goes before its value");
                let (level, used) = value::level(left, thing)?;
                (Value::Level(level), used)
            }
        })
    }

    fn write(&mut self, text: &str) {
        write(&mut self.written, text);
    }

    /// What is wrong with the next word, when it is nothing that could come here.
    fn unexpected(&self) -> String {
        let (written, such_as) = (&self.written, self.such_as());
        match self.expected() {
            none if none.is_empty() => format!("nothing goes after `{written}`"),
            expected if written.is_empty() => {
                let word = self.words.first().copied().unwrap_or_default();
                format!("`{word}` is not {expected}{such_as}")
            }
            expected => format!("after `{written}` goes {expected}{such_as}"),
        }
    }

    fn such_as(&self) -> String {
        let forms = &self.grammar.packages[self.package].forms;
        let example = self.forms.first().map(|form| forms[*form].example);
        example.map_or_else(String::new, |example| format!(", such as: {example}"))
    }

    /// Everything that could come next, in words.
    fn expected(&self) -> String {
        let mut expected = Vec::new();
        for part in self.nexts() {
            match part {
                Part::Word(word) => expected.push(format!("`{word}`")),
                Part::One(Kind::Control) | Part::Several(Kind::Control) => {
                    let things = self.grammar.things(self.package, self.place);
                    let names = things.map(|thing| format!("`{}`", thing.name));
                    let names = names.collect::<Vec<_>>();
                    match names.len() {
                        0..=MOST_NAMED => expected.extend(names),
                        _ => expected.push("a control".into()),
                    }
                }
                Part::One(kind) | Part::Several(kind) => {
                    let about = KINDS.iter().find(|(_, own, _)| *own == kind);
                    expected.extend(about.map(|(.., about)| (*about).to_owned()));
                }
            }
        }
        match expected.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, others)) => format!("{} or {last}", others.join(", ")),
            None => String::new(),
        }
    }
}

/// With one space between words, and none before a comma.
fn write(written: &mut String, text: &str) {
    if !written.is_empty() && text != "," {
        written.push(' ');
    }
    written.push_str(text);
}

fn joined(words: &[&str]) -> String {
    let mut joined = String::new();
    words.iter().for_each(|word| write(&mut joined, word));
    joined
}
