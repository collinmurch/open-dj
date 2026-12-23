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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Looping {
    #[default]
    No,
    Loop,
    Roll,
}

/// How far a mix has got, as far as reading it can tell, to find what would go wrong.
#[derive(Debug, Default)]
struct Progress {
    playing: [bool; 2],
    looping: [Looping; 2],
    beats: f64,
    /// The sliders on their way somewhere, when they get there, and which row says so.
    moving: Vec<(Control, f64, usize)>,
}

impl Progress {
    fn check(&mut self, line: &Line) -> anyhow::Result<()> {
        match &line.act {
            Act::Load(deck, _) => {
                let is_playing = self.playing[*deck as usize];
                ensure!(!is_playing, "the last song on that deck is still playing");
                self.looping[*deck as usize] = Looping::No;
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
                    DeckCommand::Loop(Some(_)) => *looping = Looping::Loop,
                    DeckCommand::Roll(Some(_)) => *looping = Looping::Roll,
                    DeckCommand::Loop(None) => *looping = Looping::No,
                    DeckCommand::Roll(None) => {
                        ensure!(*looping == Looping::Roll, "there is no roll to end");
                        *looping = Looping::No;
                    }
                    DeckCommand::CueBeat(_) => {
                        ensure!(!*playing, "it is playing, so it can only `jump to` a place");
                        *looping = Looping::No;
                    }
                    DeckCommand::SeekBeat(_) => {
                        ensure!(
                            *playing,
                            "it is not playing: `cue at` a place to start from it"
                        );
                        *looping = Looping::No;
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
                    self.looping[*deck as usize] == Looping::No,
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
                bail!("it is still on its way, from line {}", row + 1);
            }
            if let Pace::Beats(beats) = pace {
                self.moving.push((control, self.beats + beats, line.row));
            }
        }
        Ok(())
    }
}
