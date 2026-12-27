//! What happens under a moment, and when.

use super::{Body, Later, Reader, Rounds, texts};
use crate::{Error, Place, grammar::STRUCTURE, structure, tree::Node, value::Value};

/// More rounds than this are a mistake.
const MOST_ROUNDS: f64 = 1_000.0;
const BEATS_IN_A_BAR: f64 = 4.0;
/// How far off rounds may be that should add up, such as those of a third of a beat.
const NEARLY: f64 = 1e-6;

/// What lines are under, which says what they can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Under {
    At,
    After,
    /// With how many beats are in a round.
    Every(f64),
    Beat,
}

impl Reader<'_> {
    /// Everything that is under a moment: what happens then, on its beats, in rounds, and later.
    pub(super) fn body(&mut self, node: &Node<'_>, over: Under) -> Result<Body, Error> {
        self.something_under(node, "what happens then")?;
        let mut body = Body::default();
        // What each line is, in the order that they go in.
        let mut last = 0;
        for under in &node.under {
            let words = texts(&under.words);
            let is_head = self.grammar.starts(STRUCTURE, Place::Moment, &words);
            let order = if is_head {
                self.head(under, over, &mut body)?
            } else {
                self.nothing_under(under)?;
                body.says.push(self.say(under, Place::Moment, None)?);
                0
            };
            if order < last {
                let problem =
                    "first goes what happens then, and next `on beat`, `every` and `after`";
                return Err(self.wrong(under, problem));
            }
            last = order;
        }
        Ok(body)
    }

    /// Something that says when, under a moment. Returns where it goes among those beside it.
    fn head(&mut self, node: &Node<'_>, over: Under, body: &mut Body) -> Result<usize, Error> {
        let sentence = self.structure(node, Place::Moment)?;
        let row = node.row;
        match (sentence.pattern, sentence.values.as_slice()) {
            (structure::BEAT, [Value::Number(beat)]) => {
                let beats = beat - 1.0;
                Self::check_beat(beats, over, body.beats.last())
                    .map_err(|problem| self.wrong(node, problem))?;
                let under = self.body(node, Under::Beat)?;
                body.beats.push(Later {
                    row,
                    beats,
                    body: under,
                });
                Ok(1)
            }
            (structure::EVERY, [Value::Length(length), Value::Length(all)]) => {
                let count = (all / length).round();
                let problem = match over {
                    Under::At | Under::After if (count * length - all).abs() > NEARLY => {
                        Some("the rounds do not come out even in that time")
                    }
                    Under::At | Under::After if count < 2.0 => Some("that is only one round"),
                    Under::At | Under::After if count > MOST_ROUNDS => {
                        Some("that is more than a thousand rounds")
                    }
                    Under::At | Under::After => None,
                    Under::Every(_) | Under::Beat => Some("`every` goes under `at` or `after`"),
                };
                if let Some(problem) = problem {
                    return Err(self.wrong(node, problem));
                }
                let under = self.body(node, Under::Every(*length))?;
                body.rounds.push(Rounds {
                    row,
                    length: *length,
                    count: count as usize,
                    body: under,
                });
                Ok(2)
            }
            (structure::AFTER, [Value::Length(beats)]) => {
                let before = body.after.last().map_or(0.0, |later| later.beats);
                let problem = if over != Under::At {
                    Some("`after` goes under `at`, and counts from there")
                } else if beats % BEATS_IN_A_BAR != 0.0 {
                    Some("it is in whole bars, with `on beat` for what is between them")
                } else if *beats <= before {
                    Some("it comes no later than the `after` before it")
                } else {
                    None
                };
                if let Some(problem) = problem {
                    return Err(self.wrong(node, problem));
                }
                let under = self.body(node, Under::After)?;
                body.after.push(Later {
                    row,
                    beats: *beats,
                    body: under,
                });
                Ok(3)
            }
            _ => unreachable!("{} is not under a moment", sentence.pattern),
        }
    }

    fn check_beat(beats: f64, over: Under, before: Option<&Later>) -> Result<(), String> {
        let (length, longer) = match over {
            Under::At | Under::After => (
                BEATS_IN_A_BAR,
                "a bar, and what is later goes under `after`",
            ),
            Under::Every(length) => (length, "a round"),
            Under::Beat => return Err("`on beat` does not go under another".into()),
        };
        if beats == 0.0 {
            return Err("beat 1 is the moment that this is under, so its moves go there".into());
        }
        if beats < 0.0 || beats >= length {
            return Err(format!("there are {length} beats in {longer}"));
        }
        match before {
            Some(before) if beats <= before.beats => {
                Err("it comes no later than the beat before it".into())
            }
            _ => Ok(()),
        }
    }
}
