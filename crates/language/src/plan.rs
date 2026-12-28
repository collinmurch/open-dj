//! When everything happens: blocks in sequence, with whatever is concurrent within each put in
//! order.

use crate::{
    Grammar, Say, Song,
    grammar::MIXING,
    package::{Moves, Place},
    read::{Block, Body},
    value::{Level, NEARLY, Value},
};
use std::collections::HashMap;

/// The most things in a mix, so that a mistake cannot fill the memory.
const MOST: usize = 50_000;

#[derive(Clone, Debug)]
pub struct Line {
    /// Row in the text, from 0.
    pub row: usize,
    pub does: Does,
}

#[derive(Clone, Debug)]
pub enum Does {
    Prepare(usize),
    /// Waits for the start, or for a song to reach a place, in seconds.
    At(Option<(usize, f64)>),
    /// Waits this many beats from the last wait, either for a moment in the text or for something
    /// to end.
    Wait {
        beats: f64,
        is_moment: bool,
    },
    Say(Say),
    /// Something done `for` a while is over. A control returns to this level.
    Back(Say, Option<Level>),
    /// A package's block.
    Block(Say, Vec<Say>),
}

/// The row, and what is wrong there.
type Problem = (usize, String);

pub(crate) fn plan(
    blocks: &[Block],
    songs: &[Song],
    grammar: &Grammar,
) -> Result<Vec<Line>, Problem> {
    let mut plan = Plan {
        grammar,
        lines: Vec::new(),
        now: 0.0,
        put: HashMap::new(),
        held: Vec::new(),
    };
    for block in blocks {
        plan.now = 0.0;
        match block {
            Block::Prepare(song, settings) => {
                plan.add(songs[*song].row, Does::Prepare(*song));
                for say in settings {
                    plan.say(say)?;
                }
            }
            Block::At(row, place, body) => {
                plan.add(*row, Does::At(*place));
                let mut moments = Vec::new();
                find(body, 0.0, &mut moments)?;
                moments.sort_by(|one, other| {
                    let beats = one.beats.total_cmp(&other.beats);
                    beats.then(one.row.cmp(&other.row))
                });
                for say in &body.says {
                    plan.say(say)?;
                }
                for moment in moments {
                    plan.go_to(moment.beats);
                    plan.wait(moment.row, moment.beats, moment.says.is_some());
                    for say in moment.says.into_iter().flatten() {
                        plan.say(say)?;
                    }
                }
                plan.go_to(f64::INFINITY);
            }
            Block::Own(say, says) => {
                plan.add(say.row, Does::Block(say.clone(), says.clone()));
            }
        }
    }
    Ok(plan.lines)
}

struct Moment<'a> {
    row: usize,
    /// Since the `at`.
    beats: f64,
    /// `None` for the end of the last round, which is waited for though nothing happens.
    says: Option<&'a [Say]>,
}

/// Collects everything under a moment that is `from` beats after the `at`.
fn find<'a>(body: &'a Body, from: f64, moments: &mut Vec<Moment<'a>>) -> Result<(), Problem> {
    for later in body.beats.iter().chain(&body.after) {
        let beats = from + later.beats;
        moments.push(Moment {
            row: later.row,
            beats,
            says: Some(&later.body.says),
        });
        find(&later.body, beats, moments)?;
    }
    for rounds in &body.rounds {
        for round in 0..=rounds.count {
            let beats = from + round as f64 * rounds.length;
            let is_round = round < rounds.count;
            moments.push(Moment {
                row: rounds.row,
                beats,
                says: is_round.then_some(&rounds.body.says),
            });
            if is_round {
                find(&rounds.body, beats, moments)?;
            }
        }
        if moments.len() > MOST {
            return Err((rounds.row, too_much()));
        }
    }
    Ok(())
}

fn too_much() -> String {
    format!("more than {MOST} things happen by then, which is more than a mix can hold")
}

/// A control: its package, its song and its name.
type Held = (&'static str, Option<usize>, String);

struct Plan<'a> {
    grammar: &'a Grammar,
    lines: Vec<Line>,
    /// In beats since the `at`.
    now: f64,
    /// Where each control was last put, to return to after a hold.
    put: HashMap<Held, Level>,
    /// What ends and when, soonest first.
    held: Vec<(f64, Say, Option<Level>)>,
}

impl Plan<'_> {
    fn add(&mut self, row: usize, does: Does) {
        self.lines.push(Line { row, does });
    }

    fn wait(&mut self, row: usize, until: f64, is_moment: bool) {
        let beats = (until - self.now).max(0.0);
        self.now = until;
        self.add(row, Does::Wait { beats, is_moment });
    }

    /// Advances to `beats`, ending every hold that is over by then.
    fn go_to(&mut self, beats: f64) {
        let due = self
            .held
            .partition_point(|(end, ..)| *end <= beats + NEARLY);
        for (end, say, level) in self.held.drain(..due).collect::<Vec<_>>() {
            self.wait(say.row, end, false);
            self.add(say.row, Does::Back(say, level));
        }
    }

    fn say(&mut self, say: &Say) -> Result<(), Problem> {
        if self.lines.len() > MOST {
            return Err((say.row, too_much()));
        }
        self.add(say.row, Does::Say(say.clone()));
        let control = match &say.values[..] {
            [Value::Control(control), Value::Level(level), ..] => {
                Some(((say.package, say.song, control.clone()), level.clone()))
            }
            _ => None,
        };
        let beats = match (say.moves, say.values.last()) {
            (Moves::ThereAndBack, Some(Value::Length(beats))) => *beats,
            (Moves::There, _) => {
                self.put.extend(control);
                return Ok(());
            }
            _ => return Ok(()),
        };
        let level = control.map(|(control, _)| self.level_before(say, control));
        let end = self.now + beats;
        let at = self.held.partition_point(|(other, ..)| *other <= end);
        self.held.insert(at, (end, say.clone(), level.transpose()?));
        Ok(())
    }

    /// The level that a control returns to.
    fn level_before(&self, say: &Say, control: Held) -> Result<Level, Problem> {
        if let Some(level) = self.put.get(&control) {
            return Ok(level.clone());
        }
        let place = if say.song.is_some() {
            Place::Song
        } else {
            Place::Moment
        };
        let packages = self.grammar.packages();
        let package = packages
            .iter()
            .position(|package| package.name == say.package);
        let thing = self
            .grammar
            .thing(package.unwrap_or(MIXING), place, &control.2);
        let rest = thing.and_then(|thing| match thing.holds {
            crate::Holds::Amount(scale) => Some(Level::Amount(thing.rest?, scale)),
            _ => None,
        });
        rest.ok_or_else(|| {
            let problem = format!("say first where {} is, for it to go back to", control.2);
            (say.row, problem)
        })
    }
}
