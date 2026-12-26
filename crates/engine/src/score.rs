use crate::{DeckCommand, Step, Track};
use alloc::{collections::VecDeque, sync::Arc};

/// Steps waiting to be performed, and the time since the last moment among them.
#[derive(Debug)]
pub struct Score {
    steps: VecDeque<Step>,
    pub seconds: f64,
    pub beats: f64,
    /// How many steps are finished.
    pub performed: u64,
    /// Paused, so nothing is performed and no time goes by.
    pub is_held: bool,
}

impl Default for Score {
    fn default() -> Self {
        Self {
            steps: VecDeque::with_capacity(Self::CAPACITY),
            seconds: 0.0,
            beats: 0.0,
            performed: 0,
            is_held: false,
        }
    }
}

impl Score {
    /// All allocated at the start, as nothing may be while playing.
    const CAPACITY: usize = 1024;

    pub fn is_full(&self) -> bool {
        self.steps.len() == Self::CAPACITY
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// From its first step until it is dropped, as what the last ones move takes a while.
    pub fn is_under_way(&self) -> bool {
        self.performed > 0 || !self.steps.is_empty()
    }

    /// Forgets the step if there is no room, which whoever sends them must see to.
    pub fn add(&mut self, step: Step) {
        if self.steps.is_empty() {
            (self.seconds, self.beats) = (0.0, 0.0);
        }
        if !self.is_full() {
            self.steps.push_back(step);
        }
    }

    pub fn clear(&mut self) {
        self.steps.clear();
        self.performed = 0;
        self.is_held = false;
    }

    /// Those still to be loaded.
    pub fn tracks(&self) -> impl Iterator<Item = &Arc<Track>> {
        self.steps.iter().filter_map(|step| match step {
            Step::Deck(_, DeckCommand::Load(track)) => Some(track),
            _ => None,
        })
    }

    pub fn next(&self) -> Option<&Step> {
        self.steps.front()
    }

    pub fn take(&mut self) -> Option<Step> {
        let step = self.steps.pop_front()?;
        self.performed += 1;
        Some(step)
    }

    pub fn advance(&mut self, seconds: f64, beat: f64) {
        if self.is_held {
            return;
        }
        self.seconds += seconds;
        self.beats += seconds / beat;
    }

    /// Counts from now on from a moment that was `late` seconds ago.
    pub fn moment_passed(&mut self, late: f64, beat: f64) {
        (self.seconds, self.beats) = (late, late / beat);
    }
}
