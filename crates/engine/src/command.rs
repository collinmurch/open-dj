use crate::Track;
use alloc::sync::Arc;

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
    Crossfader(f32),
    /// As `Crossfader`, but gently.
    EaseCrossfader(f32),
}

#[derive(Clone, Debug)]
pub enum DeckCommand {
    /// The sender must keep its own `Arc` until the engine has let go, so the engine never frees.
    Load(Arc<Track>),
    TogglePlay,
    /// Does what `CueAction` says it would do now.
    Cue,
    /// Ends `CueAction::Listen`, back at the cue point. Otherwise does nothing.
    ReleaseCue,
    SeekSeconds(f64),
    /// Takes hold of the track, like a hand on a record. It then moves, audibly, only by `Drag`.
    Grab,
    /// Moves a held track by this many seconds of its own time.
    Drag(f64),
    Release,
    JumpBeats(f64),
    /// Also stops this deck following the other.
    Tempo(f64),
    /// As `Tempo`, but gently.
    EaseTempo(f64),
    /// Shifts a playing track by this many seconds, by briefly bending its speed. Asked for faster
    /// than that can go, the rest is forgotten.
    Bend(f64),
    /// Follow the other deck's beats, or stop. Whenever one deck plays alone, it leads.
    ToggleSync,
    ToggleMonitor,
    TrimDb(f32),
    /// As `TrimDb`, but gently.
    EaseTrimDb(f32),
    EqDb(Band, f32),
    /// As `EqDb`, but gently.
    EaseEqDb(Band, f32),
    Fader(f32),
    /// As `Fader`, but gently.
    EaseFader(f32),
}
