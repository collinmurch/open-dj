use crate::{DeckCommand, Step, Track};
use alloc::{collections::VecDeque, sync::Arc};

/// Steps waiting to be performed, and the time since the last moment.
#[derive(Clone, Debug)]
pub struct Score {
    steps: VecDeque<Step>,
    pub seconds: f64,
    pub beats: f64,
    pub performed: u64,
    /// Paused: no steps are performed and no time passes.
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
    /// Allocated up front, since nothing may allocate while playing.
    const CAPACITY: usize = 1024;

    pub fn is_full(&self) -> bool {
        self.steps.len() == Self::CAPACITY
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Drops the step if full, so senders must check for room.
    pub fn add(&mut self, step: Step) {
        if !self.is_full() {
            self.steps.push_back(step);
        }
    }

    pub fn fill(&mut self, steps: &mut impl Iterator<Item = Step>) {
        while !self.is_full()
            && let Some(step) = steps.next()
        {
            self.add(step);
        }
    }

    pub fn clear(&mut self) {
        self.steps.clear();
        (self.seconds, self.beats) = (0.0, 0.0);
        self.performed = 0;
        self.is_held = false;
    }

    /// Drops all steps. Without `has_room`, frees their memory too.
    pub fn empty(&mut self, has_room: bool) {
        let capacity = if has_room { Self::CAPACITY } else { 0 };
        self.steps = VecDeque::with_capacity(capacity);
    }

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
        // Time only counts while a step is waiting.
        if self.is_held || self.steps.is_empty() {
            return;
        }
        self.seconds += seconds;
        self.beats += seconds / beat;
    }

    /// Restarts the count from a moment `late` seconds ago.
    pub fn moment_passed(&mut self, late: f64, beat: f64) {
        (self.seconds, self.beats) = (late, late / beat);
    }
}
