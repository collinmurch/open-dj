//! What a mix does, line by line, and whether that could go as written.

use crate::{
    Control,
    language::{Act, Line, NEARLY, Parser},
};
use anyhow::{Context as _, bail, ensure};
use engine::{DeckCommand, Moment, Pace, Step};

/// A mix, ready to perform.
#[derive(Clone, Debug)]
pub struct Mix {
    pub text: Vec<String>,
    pub lines: Vec<Line>,
}

impl Mix {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let lines = Parser::default().parse(text.lines().enumerate())?;
        let text = text.lines().map(str::to_owned).collect::<Vec<_>>();
        let mut progress = Progress::default();
        for line in &lines {
            let place = || format!("line {}: {}", line.row + 1, text[line.row].trim());
            progress.check(line).with_context(place)?;
        }
        Ok(Self { text, lines })
    }
}

/// How far a mix has got, as far as reading it can tell, to find what would go wrong.
#[derive(Debug, Default)]
struct Progress {
    playing: [bool; 2],
    looping: [bool; 2],
    beats: f64,
    /// The controls on their way somewhere, or held there, until when, and which row says so.
    moving: Vec<(Control, f64, usize)>,
}

impl Progress {
    fn check(&mut self, line: &Line) -> anyhow::Result<()> {
        match &line.act {
            Act::Load(deck, _) => {
                let is_playing = self.playing[*deck as usize];
                ensure!(!is_playing, "the last song on that deck is still playing");
                self.looping[*deck as usize] = false;
                let on_deck = |control| matches!(control, Control::Deck(id, _) if id == *deck);
                self.moving.retain(|(control, ..)| !on_deck(*control));
            }
            Act::Step(Step::Deck(deck, command)) => {
                let (playing, looping) = (
                    &mut self.playing[*deck as usize],
                    &mut self.looping[*deck as usize],
                );
                match command {
                    DeckCommand::Play(on) => *playing = *on,
                    DeckCommand::Loop(length) => *looping = length.is_some(),
                    DeckCommand::Roll(Some(_)) => {
                        ensure!(!*looping, "it is going round a loop already");
                    }
                    DeckCommand::SeekBeat(_) => {
                        ensure!(
                            *playing,
                            "it is not playing: under `prepare`, `cue at` a place to start from it"
                        );
                        *looping = false;
                    }
                    _ => {}
                }
            }
            Act::Step(Step::Wait(Moment::Reaches(deck, _))) => {
                ensure!(
                    self.playing[*deck as usize],
                    "it never gets there, as it is not playing"
                );
                ensure!(
                    !self.looping[*deck as usize],
                    "it never gets there, as it is going round a loop"
                );
                self.moving.clear();
            }
            Act::Step(Step::Wait(Moment::Beats(beats))) => self.beats += beats,
            // How many beats go by depends on the songs.
            Act::Step(Step::Wait(Moment::Seconds(_))) => self.moving.clear(),
            Act::Step(Step::Crossfader(..)) => {}
        }
        if let Some((control, pace)) = line.shows {
            self.moving.retain(|(_, end, _)| *end > self.beats + NEARLY);
            let mut moving = self.moving.iter();
            if let Some((_, _, row)) = moving.find(|(moving, ..)| *moving == control) {
                bail!("line {} is not done with it yet", row + 1);
            }
            if let Pace::Beats(beats) = pace {
                self.moving.push((control, self.beats + beats, line.row));
            }
        }
        Ok(())
    }
}
