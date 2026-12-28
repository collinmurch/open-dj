//! What a mix does, one thing after another, and whether that could go as written.

use crate::{Control, DeckControl, mixing};
use engine::{DeckCommand, DeckId, Moment, Pace, Step};
use language::{Does, Error, Grammar, Package, Say, Shade};
use std::ops::Range;

/// How far off lengths may be that should add up, such as thirds of a beat.
const NEARLY: f64 = 1e-6;

/// A mix, ready to perform.
#[derive(Clone, Debug)]
pub struct Mix {
    pub text: Vec<String>,
    pub lines: Vec<Line>,
    /// What some parts of each row of the text are.
    pub(crate) shades: Vec<Vec<(Range<usize>, Shade)>>,
}

/// One thing that a mix does, or waits for.
#[derive(Clone, Debug)]
pub struct Line {
    pub act: Act,
    /// What to watch while it happens.
    pub shows: Vec<Control>,
    /// For how long that goes on.
    pub pace: Pace,
    /// Where it is in the text, counted from 0.
    pub row: usize,
    /// It waits for a moment that is written there, not for the end of something.
    pub(crate) is_moment: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Puts the track with this title on a deck.
    Load(DeckId, String),
    Step(Step),
    /// Up to the package that has it, when the mix gets there.
    Say(Say),
    /// The same, with all that is under it.
    Block(Say, Vec<Say>),
}

impl Act {
    /// The deck whose song it is about.
    pub(crate) fn deck(&self) -> Option<DeckId> {
        match self {
            Self::Load(deck, _) | Self::Step(Step::Deck(deck, _)) => Some(*deck),
            _ => None,
        }
    }
}

impl Line {
    pub(crate) fn waits(&self) -> bool {
        matches!(self.act, Act::Step(Step::Wait(_)))
    }

    /// Whether another does the same, wherever it is written.
    pub(crate) fn does_as(&self, other: &Self) -> bool {
        let does = |line: &Self| (line.pace, line.is_moment);
        self.act == other.act && self.shows == other.shows && does(self) == does(other)
    }
}

/// Every word that a mix can have, with those of `packages` once they are imported.
pub fn grammar(packages: Vec<Package>) -> Result<Grammar, String> {
    Grammar::new(mixing::package(), packages)
}

impl Mix {
    /// With only the words that any mix has.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let grammar = grammar(Vec::new()).map_err(anyhow::Error::msg)?;
        Ok(Self::parse_with(text, &grammar)?)
    }

    pub fn parse_with(text: &str, grammar: &Grammar) -> Result<Self, Error> {
        let mix = language::Mix::read(text, grammar)?;
        let mut writer = Writer::new(&mix.songs);
        for line in mix.lines {
            let row = line.row;
            let result = writer.write(line);
            result.map_err(|problem| Error::new(text, row, problem))?;
        }
        Ok(Self {
            text: text.lines().map(str::to_owned).collect(),
            lines: writer.lines,
            shades: mix.shades,
        })
    }
}

/// Turns what was written into what happens.
struct Writer<'a> {
    songs: &'a [language::Song],
    lines: Vec<Line>,
    progress: Progress,
    /// Which decks have been given a song.
    is_used: [bool; 2],
    /// What was last asked of all songs.
    tempo: Option<Step>,
}

impl<'a> Writer<'a> {
    fn new(songs: &'a [language::Song]) -> Self {
        Self {
            songs,
            lines: Vec::new(),
            progress: Progress::default(),
            is_used: [false; 2],
            tempo: None,
        }
    }

    fn deck(&self, song: usize) -> DeckId {
        DeckId::ALL[self.songs[song].deck]
    }

    fn write(&mut self, line: language::Line) -> Result<(), String> {
        let row = line.row;
        let plain = |act| Line {
            act,
            shows: Vec::new(),
            pace: Pace::AT_ONCE,
            row,
            is_moment: false,
        };
        let moment = |moment, is_moment| Line {
            is_moment,
            ..plain(Act::Step(Step::Wait(moment)))
        };
        let moved = |moved: mixing::Move| Line {
            shows: moved.controls,
            pace: moved.pace,
            ..plain(Act::Step(moved.step))
        };
        let line = match line.does {
            Does::Prepare(song) => {
                let deck = self.deck(song);
                self.add(Line {
                    shows: vec![Control::Deck(deck, DeckControl::Panel)],
                    ..plain(Act::Load(deck, self.songs[song].title.clone()))
                })?;
                for step in self.settle_in(deck) {
                    self.add(plain(Act::Step(step)))?;
                }
                return Ok(());
            }
            Does::At(None) => moment(Moment::Beats(0.0), true),
            Does::At(Some((song, time))) => moment(Moment::Reaches(self.deck(song), time), true),
            Does::Wait { beats, is_moment } => moment(Moment::Beats(beats), is_moment),
            Does::Say(say) if say.package == mixing::NAME => {
                let deck = say.song.map(|song| self.deck(song));
                let begun = mixing::begin(&say, deck)?;
                if let Step::Bpm(..) = &begun.step {
                    self.tempo = Some(begun.step.clone());
                }
                moved(begun)
            }
            Does::Say(say) => plain(Act::Say(say)),
            Does::Back(say, level) if say.package == mixing::NAME => {
                let deck = say.song.map(|song| self.deck(song));
                moved(mixing::back(&say, deck, level.as_ref())?)
            }
            Does::Back(say, _) => {
                return Err(format!(
                    "{} cannot do anything `for` a while yet",
                    say.package
                ));
            }
            Does::Block(say, says) => {
                // Anything may have been done to the decks by then.
                self.progress = Progress::default();
                plain(Act::Block(say, says))
            }
        };
        self.add(line)
    }

    /// Loading a song leaves its deck as it was, but for its tempo. All songs go at the same one, so it
    /// follows the other if there is one.
    fn settle_in(&mut self, deck: DeckId) -> Vec<Step> {
        self.is_used[deck as usize] = true;
        let follows = self.is_used[deck.other() as usize];
        let sync = Step::Deck(deck, DeckCommand::Sync(follows));
        let tempo = self.tempo.clone().filter(|_| !follows);
        let tempo = tempo.map(|step| match step {
            Step::Bpm(bpm, _) => Step::Bpm(bpm, Pace::AT_ONCE),
            step => step,
        });
        let steps = mixing::at_rest(deck).chain([sync]).chain(tempo);
        steps.collect()
    }

    fn add(&mut self, line: Line) -> Result<(), String> {
        self.progress.check(&line)?;
        self.lines.push(line);
        Ok(())
    }
}

/// How far a mix has got, as far as reading it can tell, to find what would go wrong.
#[derive(Debug, Default)]
struct Progress {
    /// `None` while nobody can tell.
    playing: [Option<bool>; 2],
    looping: [bool; 2],
    /// How far into each song it surely is, in seconds, while that can be told.
    reached: [Option<f64>; 2],
    beats: f64,
    /// The controls that have been put somewhere since time last went by, and which row says so.
    put: Vec<(Control, usize)>,
    /// The controls on their way somewhere, or held there, until when, and which row says so.
    moving: Vec<(Control, f64, usize)>,
}

impl Progress {
    fn check(&mut self, line: &Line) -> Result<(), String> {
        match &line.act {
            Act::Load(deck, _) => {
                if self.playing[*deck as usize] == Some(true) {
                    return Err("the last song on that deck is still playing".into());
                }
                self.playing[*deck as usize] = Some(false);
                self.looping[*deck as usize] = false;
                self.reached[*deck as usize] = Some(0.0);
                let on_deck = |control| matches!(control, Control::Deck(id, _) if id == *deck);
                self.moving.retain(|(control, ..)| !on_deck(*control));
                self.put.retain(|(control, _)| !on_deck(*control));
            }
            Act::Step(Step::Deck(deck, command)) => self.check_deck(*deck, command)?,
            Act::Step(Step::Wait(Moment::Reaches(deck, time))) => {
                let reached = &mut self.reached[*deck as usize];
                let is_past = reached.is_some_and(|reached| *time <= reached);
                let problem = match (self.playing[*deck as usize], self.looping[*deck as usize]) {
                    (Some(false), _) => "it is not playing",
                    (_, true) => "it is going round a loop",
                    _ if is_past => "it is past there already",
                    // How many beats go by until then depends on the song.
                    _ => {
                        *reached = reached.map(|_| *time);
                        self.moving.clear();
                        self.put.clear();
                        return Ok(());
                    }
                };
                return Err(format!("it never gets there, as {problem}"));
            }
            Act::Step(Step::Wait(Moment::Beats(beats))) => {
                self.beats += beats;
                if *beats > NEARLY {
                    self.put.clear();
                }
            }
            Act::Step(_) | Act::Say(_) | Act::Block(..) => {}
        }
        self.moving.retain(|(_, end, _)| *end > self.beats + NEARLY);
        for control in &line.shows {
            let mut moving = self.moving.iter();
            if let Some((_, _, row)) = moving.find(|(moving, ..)| moving == control) {
                return Err(format!("line {} is not done with it yet", row + 1));
            }
            if line.pace == Pace::AT_ONCE {
                let mut put = self.put.iter();
                if let Some((_, row)) = put.find(|(put, row)| put == control && *row != line.row) {
                    return Err(format!("line {} has just put it somewhere else", row + 1));
                }
                self.put.push((*control, line.row));
            }
            if let Pace::Beats(beats) = line.pace {
                self.moving.push((*control, self.beats + beats, line.row));
            }
        }
        Ok(())
    }

    fn check_deck(&mut self, deck: DeckId, command: &DeckCommand) -> Result<(), String> {
        let (playing, looping) = (
            &mut self.playing[deck as usize],
            &mut self.looping[deck as usize],
        );
        match command {
            DeckCommand::Play(on) => *playing = Some(*on),
            DeckCommand::Loop(length) => *looping = length.is_some(),
            DeckCommand::CueBeat(_) if *looping => {
                return Err("`cue at` goes before `loop`, which starts there".into());
            }
            DeckCommand::CueBeat(time) => self.reached[deck as usize] = Some(*time),
            DeckCommand::Roll(Some(_)) if *looping => {
                return Err("it is going round a loop already".into());
            }
            DeckCommand::SeekBeat(_) if *playing == Some(false) => {
                let problem = "it is not playing. To start from there, write under its `prepare` \
                               such as: cue at 2:25";
                return Err(problem.into());
            }
            DeckCommand::SeekBeat(time) => {
                *looping = false;
                let reached = &mut self.reached[deck as usize];
                *reached = reached.map(|_| *time);
            }
            _ => {}
        }
        Ok(())
    }
}
