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

#[derive(Clone, Debug)]
pub enum Command {
    Deck(DeckId, DeckCommand),
    /// 0 is fully deck A, 1 is fully deck B.
    Crossfader(f32),
}

#[derive(Clone, Debug)]
pub enum DeckCommand {
    /// The sender must keep its own `Arc` until the engine has let go, so the engine never frees.
    Load(Arc<Track>),
    TogglePlay,
    /// Playing: return to the cue point and stop. Stopped: move the cue point here.
    Cue,
    SeekSeconds(f64),
    JumpBeats(f64),
    Tempo(f64),
    /// Momentary speed offset, as a fraction of the current speed. Zero releases it.
    Nudge(f64),
    /// Follow the other deck's beats, or stop following it.
    ToggleSync,
    ToggleMonitor,
    TrimDb(f32),
    EqDb(Band, f32),
    Fader(f32),
}
