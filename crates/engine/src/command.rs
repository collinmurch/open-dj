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
    /// Playing, or at the end: return to the cue point and stop.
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
    /// Tempo for both decks, in BPM. Sync is unaffected.
    Bpm(f64, Pace),
    /// 0 is only the monitored decks, 1 is only what the room hears. Not available to scores.
    HeadphoneMix(f32, Pace),
    HeadphoneVolume(f32, Pace),
    /// Appends to the score, which the engine performs in time with the music.
    Later(Step),
    /// Drops the steps from this one on, counted like `Snapshot::performed`. Others follow in their place. Steps
    /// already performed are unaffected.
    Rewrite(u64),
    /// Clears the score. Moves in progress finish.
    DropScore,
    /// Stops every move in progress where it is.
    Settle,
    /// Stops every playing deck, the score and its moves. Silences everything, even echoes.
    Pause,
    /// Resumes the score, and the decks that `Pause` stopped unless they have been used since.
    Resume,
    /// Undoes everything done by hand, except to the headphones, in an engine that has rehearsed.
    Restore,
    /// Switches to another engine, such as one that has rehearsed. Keeps the headphone settings,
    /// and stays paused if the score is.
    Become(Box<Engine>),
}

/// One step of a score. Moves are instant; only waits take time.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Deck(DeckId, DeckCommand),
    Crossfader(f32, Pace),
    Bpm(f64, Pace),
    Wait(Moment),
    /// No effect on the engine. Tells the sender when it was reached, through
    /// `Snapshot::performed`.
    Event,
}

impl Step {
    pub fn command(self) -> Option<Command> {
        match self {
            Self::Deck(id, command) => Some(Command::Deck(id, command)),
            Self::Crossfader(position, pace) => Some(Command::Crossfader(position, pace)),
            Self::Bpm(bpm, pace) => Some(Command::Bpm(bpm, pace)),
            Self::Wait(_) | Self::Event => None,
        }
    }
}

/// When a score resumes. Lengths are measured from the previous moment, so lateness never
/// accumulates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moment {
    Seconds(f64),
    /// Beats of the deck that sets the tempo.
    Beats(f64),
    /// When a deck reaches the beat nearest to this many seconds into its track.
    Reaches(DeckId, f64),
}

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
    Cue,
    /// Ends `CueAction::Listen` and returns to the cue point. Otherwise does nothing.
    ReleaseCue,
    SeekSeconds(f64),
    /// Jumps to the beat nearest to this many seconds in.
    SeekBeat(f64),
    /// `SeekBeat`, and moves the cue point there too.
    CueBeat(f64),
    /// Loops this many beats from the one nearest the playhead, or resizes the current loop. `None`
    /// or moving the playhead ends it.
    Loop(Option<f64>),
    /// A loop under which the track keeps going: `None` jumps to where it would have been. Without
    /// a roll, `None` does nothing.
    Roll(Option<f64>),
    /// Holds the track like a hand on a record. Only `Drag` then moves it, audibly.
    Grab,
    /// Moves a held track by this many seconds of track time.
    Drag(f64),
    Release,
    JumpBeats(f64),
    /// Also turns off this deck's sync.
    Tempo(f64, Pace),
    /// Semitones, rounded to the nearest. Does not affect speed.
    Key(f64),
    /// Shifts a playing track by this many seconds by briefly bending its speed. Anything beyond
    /// the speed limit is dropped.
    Bend(f64),
    /// Toggles following the other deck's beats. A deck playing alone always leads.
    ToggleSync,
    Sync(bool),
    ToggleMonitor,
    TrimDb(f32, Pace),
    EqDb(Band, f32, Pace),
    Fader(f32, Pace),
    /// Below 0 removes highs, above 0 removes lows.
    Filter(f32, Pace),
    /// Volume of each repeat of the last beat, relative to the one before. Applied after the fader
    /// and crossfader, so it outlasts them.
    Echo(f32, Pace),
}
