//! What has to be true of everything declared, so that no line can be read in two ways.

use super::{Grammar, Kind, MIXING, Part, STRUCTURE, Sentence, checked_name, is_word, of_kind};
use crate::package::{Holds, Package, Place};

impl Grammar {
    /// That whatever is written can only be read one way.
    pub(super) fn check(&self) -> Result<(), String> {
        (0..self.packages.len()).try_for_each(|package| self.check_package(package))
    }

    fn check_package(&self, package: usize) -> Result<(), String> {
        const PLACES: [Place; 5] = [
            Place::Left,
            Place::Setting,
            Place::Moment,
            Place::Song,
            Place::Block,
        ];
        let Package { name, forms, .. } = &self.packages[package];
        checked_name(name)?;
        let is_taken = self.packages[..package]
            .iter()
            .any(|other| other.name == *name);
        if is_taken {
            return Err(format!("two packages are called {name}"));
        }
        for place in PLACES {
            let wrong = |problem| format!("{name}: {problem}");
            self.check_things(package, place).map_err(wrong)?;
            let here = self.forms(package, place);
            self.check_from(package, place, &here, 0).map_err(wrong)?;
            self.check_names(package, place, &here).map_err(wrong)?;
            for form in here.iter().map(|form| &forms[*form]) {
                let words = crate::tree::words(form.example).map_err(wrong)?;
                let words = words.iter().map(|word| word.text).collect::<Vec<_>>();
                if !self.is_reached(package, place, &words) {
                    let problem = format!("nothing leads to `{}` where it would be", form.pattern);
                    return Err(wrong(problem));
                }
                let example = self.read(package, place, &words);
                let is_its_own = |example: &Sentence| example.pattern == form.pattern;
                if !example.as_ref().is_ok_and(is_its_own) {
                    let (example, pattern) = (form.example, form.pattern);
                    return Err(format!(
                        "{name}: `{example}` is not an example of `{pattern}`"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether a line like this is ever looked for in this package. Only the words for mixing go after a
    /// song's name, and without their own, where those of the language come first.
    fn is_reached(&self, package: usize, place: Place, words: &[&str]) -> bool {
        match (package, place) {
            (STRUCTURE, _) => true,
            (MIXING, Place::Left | Place::Block) => false,
            (MIXING, _) => !self.starts(STRUCTURE, place, words),
            _ => place != Place::Song,
        }
    }

    /// That names are only introduced by the language itself, and that it is clear which song a mark is in.
    fn check_names(&self, package: usize, place: Place, here: &[usize]) -> Result<(), String> {
        for form in here {
            let has = |kind| self.parts[package][*form].contains(&Part::One(kind));
            let pattern = self.packages[package].forms[*form].pattern;
            if has(Kind::Name) && package != STRUCTURE {
                return Err(format!(
                    "`{pattern}`: only the language itself introduces names"
                ));
            }
            if has(Kind::Mark) && ![Place::Song, Place::Setting].contains(&place) {
                return Err(format!(
                    "`{pattern}`: a MARK is in the song that a line is about"
                ));
            }
        }
        Ok(())
    }

    /// That no name of a thing is the start of another, so it is clear where each ends.
    fn check_things(&self, package: usize, place: Place) -> Result<(), String> {
        let names = self.things(package, place).map(|thing| &thing.name);
        let names = names.map(|name| name.split(' ').collect::<Vec<_>>());
        let names = names.collect::<Vec<_>>();
        for (at, name) in names.iter().enumerate() {
            if let Some(word) = name.iter().find(|word| **word != "N" && !is_word(word)) {
                return Err(format!("`{word}` cannot be in the name of a thing"));
            }
            let mut others = names.iter().enumerate();
            if let Some((_, other)) =
                others.find(|(other, words)| *other != at && words.starts_with(name))
            {
                let (name, other) = (name.join(" "), other.join(" "));
                return Err(format!("`{name}` is how `{other}` starts"));
            }
        }
        Ok(())
    }

    /// That wherever these forms part, after as many `steps`, the next word says which it is.
    fn check_from(
        &self,
        package: usize,
        place: Place,
        alive: &[usize],
        step: usize,
    ) -> Result<(), String> {
        let parts = &self.parts[package];
        let pattern = |form: usize| self.packages[package].forms[form].pattern;
        let (ended, alive) = alive
            .iter()
            .partition::<Vec<usize>, _>(|form| parts[**form].len() == step);
        if let [one, _, ..] = ended[..] {
            return Err(format!("`{}` is there twice", pattern(one)));
        }
        let mut nexts = Vec::new();
        for form in &alive {
            let next = parts[*form][step];
            let clash = nexts.iter().any(|other| match (*other, next) {
                _ if *other == next => false,
                (Part::Word(_), Part::Word(_)) => false,
                (Part::Word(word), value) | (value, Part::Word(word)) => {
                    of_kind(value).is_some_and(|(kind, _)| self.may_be(package, place, kind, word))
                }
                _ => true,
            });
            if clash {
                return Err(format!(
                    "`{}` can be taken for another where it says {next:?}",
                    pattern(*form)
                ));
            }
            let has_control = parts[*form][..step].contains(&Part::One(Kind::Control));
            if of_kind(next).is_some_and(|(kind, _)| kind == Kind::Level) && !has_control {
                return Err(format!("`{}`: no CONTROL has that VALUE", pattern(*form)));
            }
            if !nexts.contains(&next) {
                nexts.push(next);
            }
        }
        nexts.into_iter().try_for_each(|next| {
            let on = alive.iter().filter(|form| parts[**form][step] == next);
            let on = on.copied().collect::<Vec<_>>();
            self.check_from(package, place, &on, step + 1)
        })
    }

    /// Whether a value could be written like this word. A name could be any.
    fn may_be(&self, package: usize, place: Place, kind: Kind, word: &str) -> bool {
        match kind {
            // They start with a digit, a sign or a quote, or have a dot.
            Kind::Length | Kind::Duration | Kind::Time | Kind::Number => false,
            Kind::Text | Kind::SongMark => false,
            Kind::Deck => ["a", "b"].contains(&word),
            Kind::Name | Kind::Mark => true,
            Kind::Control => {
                let mut names = self.things(package, place).map(|thing| &thing.name);
                names.any(|name| name.split(' ').next() == Some(word))
            }
            Kind::Level => self.things(package, place).any(|thing| match thing.holds {
                Holds::Amount(scale) => scale.names.iter().any(|(name, _)| *name == word),
                Holds::Switch => ["on", "off"].contains(&word),
                Holds::Length => word == "off",
                Holds::Nothing | Holds::Time | Holds::Text => false,
            }),
        }
    }
}
