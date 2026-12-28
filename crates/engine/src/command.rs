use crate::{Engine, Track};
use alloc::{boxed::Box, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeckId {
    A,
    B,
}

impl DeckId {
    pub const ALL: [Self; 2] = [Self::A, Self::B];

    pub const fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Band {
    Low,
    Mid,
    High,
}

impl Band {
    pub const ALL: [Self; 3] = [Self::Low, Self::Mid, Self::High];
}

/// What the cue button would do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueAction {
    /// Playing, or at the end: go back to the cue point and stop.
    Return,
    /// Stopped at the cue point: play from it until released.
    Listen,
    /// Stopped anywhere else: move the cue point here.
    Set,
}

#[derive(Clone, Debug)]
pub enum Command {
    Deck(DeckId, DeckCommand),
    /// 0 is fully deck A, 1 is fully deck B.
    Crossfader(f32, Pace),
    /// How many beats per minute both decks should go at. Whichever follows the other still does.
    Bpm(f64, Pace),
    /// 0 is only the monitored decks, 1 is only what the room hears. No score can ask for this.
    HeadphoneMix(f32, Pace),
    HeadphoneVolume(f32, Pace),
    /// Adds to the end of the score, which the engine performs by itself, in time with the music.
    Later(Step),
    /// Forgets the steps of the score from this one on, counted as `Snapshot::performed` counts, for others
    /// to come in their place. Those that have been performed by then stay as they are.
    Rewrite(u64),
    /// Forgets the rest of the score. What it was moving goes on to where it was going.
    DropScore,
    /// Stops every control that is on its way somewhere, where it has got to.
    Settle,
    /// Stops every deck that is playing, and the score with whatever it is moving. All is silent, even
    /// an echo.
    Pause,
    /// Goes on from there, with the decks that `Pause` stopped, unless they have been used since.
    Resume,
    /// Undoes all that hands have done to an engine that has rehearsed, but for the headphones: all is as
    /// the score alone would have it by now.
    Restore,
    /// Goes over to an engine that has been somewhere else, such as one that has rehearsed. The
    /// headphones stay as they are, and if the score is paused, so is the other.
    Become(Box<Engine>),
}

/// Part of a score. Moves happen at once, one after another; only waiting takes time.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Deck(DeckId, DeckCommand),
    Crossfader(f32, Pace),
    Bpm(f64, Pace),
    Wait(Moment),
    /// Nothing for the engine, but it tells whoever sent it, by `Snapshot::performed`, when that was.
    Event,
}

impl Step {
    /// What does this at once, if there is anything to do.
    pub fn command(self) -> Option<Command> {
        match self {
            Self::Deck(id, command) => Some(Command::Deck(id, command)),
            Self::Crossfader(position, pace) => Some(Command::Crossfader(position, pace)),
            Self::Bpm(bpm, pace) => Some(Command::Bpm(bpm, pace)),
            Self::Wait(_) | Self::Event => None,
        }
    }
}

/// When a score goes on. Lengths are measured from the moment before, so lateness never adds up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moment {
    Seconds(f64),
    /// Of the deck that sets the tempo.
    Beats(f64),
    /// When a deck reaches the beat nearest to this many seconds into its track.
    Reaches(DeckId, f64),
}

/// How long a control takes to get where it is going.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// Quick, but not abrupt.
    Gentle,
    Seconds(f64),
    Beats(f64),
}

impl Pace {
    pub const AT_ONCE: Self = Self::Seconds(0.0);

    /// `None` leaves it to the control.
    pub(crate) fn seconds(self, beat: f64) -> Option<f64> {
        match self {
            Self::Gentle => None,
            Self::Seconds(seconds) => Some(seconds),
            Self::Beats(beats) => Some(beats * beat),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DeckCommand {
    /// The sender must keep its own `Arc` until the engine has let go, so the engine never frees.
    Load(Arc<Track>),
    TogglePlay,
    Play(bool),
    /// Does what `CueAction` says it would do now.
    Cue,
    /// Ends `CueAction::Listen`, back at the cue point. Otherwise does nothing.
    ReleaseCue,
    SeekSeconds(f64),
    /// To the beat nearest to this many seconds in.
    SeekBeat(f64),
    /// As `SeekBeat`, and moves the cue point there too.
    CueBeat(f64),
    /// Repeats this many beats, from the one nearest the playhead, or changes how much of a loop
    /// repeats. `None` plays on. Moving the playhead also ends it.
    Loop(Option<f64>),
    /// As `Loop`, but the track goes on unheard underneath: `None` returns to where it would have
    /// been by now. Without a roll, `None` does nothing.
    Roll(Option<f64>),
    /// Takes hold of the track, like a hand on a record. It then moves, audibly, only by `Drag`.
    Grab,
    /// Moves a held track by this many seconds of its own time.
    Drag(f64),
    Release,
    JumpBeats(f64),
    /// Also stops this deck following the other.
    Tempo(f64, Pace),
    /// How many semitones higher the track sounds, to the nearest one. Its speed stays the same.
    Key(f64),
    /// Shifts a playing track by this many seconds, by briefly bending its speed. Asked for faster
    /// than that can go, the rest is forgotten.
    Bend(f64),
    /// Follow the other deck's beats, or stop. Whenever one deck plays alone, it leads.
    ToggleSync,
    Sync(bool),
    ToggleMonitor,
    TrimDb(f32, Pace),
    EqDb(Band, f32, Pace),
    Fader(f32, Pace),
    /// Below 0 takes away the highs, more and more towards -1. Above 0 takes away the lows.
    Filter(f32, Pace),
    /// How loud each repeat of the last beat is, against the one before. It comes after the fader
    /// and crossfader, so it goes on when they close.
    Echo(f32, Pace),
}
