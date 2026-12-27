//! What the pane at the bottom can show.

use crate::theme::SEPARATOR;

pub const GAP: f32 = 2.0;
pub const MARGIN: f32 = 6.0;
/// Enough to show every tab.
pub const LEAST_HEIGHT: f32 = 2.0 * MARGIN + 3.0 * ROW + 3.0 * GAP + SEPARATOR;
pub const ROW: f32 = 26.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Music,
    Mixes,
    /// The text of the mix being performed. It is there only as long as the mix is.
    Performance,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Music, Self::Mixes, Self::Performance];

    pub fn name(self) -> &'static str {
        match self {
            Self::Music => "tab.music",
            Self::Mixes => "tab.mixes",
            Self::Performance => "tab.performance",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::Mixes => "Mixes",
            Self::Performance => "Performance",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Mixes => "mix",
            Self::Performance => "speaker",
        }
    }

    /// Whether it is only there for as long as what it shows is.
    pub fn is_passing(self) -> bool {
        match self {
            Self::Music | Self::Mixes => false,
            Self::Performance => true,
        }
    }
}

/// Which tab was chosen last, and which to go back to once a performance is over.
#[derive(Clone, Copy, Debug)]
pub struct Tabs {
    chosen: Tab,
    before: Tab,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            chosen: Tab::Music,
            before: Tab::Music,
        }
    }
}

impl Tabs {
    pub fn choose(&mut self, tab: Tab) {
        if self.chosen != Tab::Performance {
            self.before = self.chosen;
        }
        self.chosen = tab;
    }

    /// The one to show, of those there are.
    pub fn shown(&self, is_there: impl Fn(Tab) -> bool) -> Tab {
        match is_there(self.chosen) {
            true => self.chosen,
            false => self.before,
        }
    }
}
