use crate::{DeckCommand, Step, Track};
use alloc::{collections::VecDeque, sync::Arc};

/// Steps waiting to be performed, and the time since the last moment among them.
#[derive(Clone, Debug)]
pub struct Score {
    steps: VecDeque<Step>,
    pub seconds: f64,
    pub beats: f64,
    /// How many steps are finished.
    pub performed: u64,
    /// More steps are on their way, so time goes by even if there is none to wait for.
    is_unfinished: bool,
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
            is_unfinished: false,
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

    /// Forgets the step if there is no room, which whoever sends them must see to.
    pub fn add(&mut self, step: Step) {
        if !self.is_full() {
            self.steps.push_back(step);
            self.is_unfinished = false;
        }
    }

    /// Adds as many as there is room for.
    pub fn fill(&mut self, steps: &mut impl Iterator<Item = Step>) {
        while !self.is_full()
            && let Some(step) = steps.next()
        {
            self.add(step);
        }
    }

    /// Forgets the steps from this one on, counted from the first ever performed. Others come instead.
    pub fn rewrite(&mut self, from: u64) {
        self.steps
            .truncate(from.saturating_sub(self.performed) as usize);
        self.is_unfinished = true;
    }

    pub fn clear(&mut self) {
        self.steps.clear();
        self.is_unfinished = false;
        (self.seconds, self.beats) = (0.0, 0.0);
        self.performed = 0;
        self.is_held = false;
    }

    /// Lets go of its steps, and has room for others or not.
    pub fn empty(&mut self, has_room: bool) {
        let capacity = if has_room { Self::CAPACITY } else { 0 };
        self.steps = VecDeque::with_capacity(capacity);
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
        // With nothing to wait for, the last moment is not to count from.
        if self.is_held || self.steps.is_empty() && !self.is_unfinished {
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
