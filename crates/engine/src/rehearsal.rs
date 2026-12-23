use crate::{Command, DeckCommand, DeckId, Engine, Step, mixer::CHUNK};

/// Long enough for filters to be as they would have been, and an echo to have a beat to repeat.
const HEARD_SECONDS: f64 = 4.0;
/// Longer than any song, so what is still waited for will not come.
const LONGEST_WAIT_SECONDS: f64 = 3_600.0;

impl Engine {
    /// An engine that has performed the first `count` of `steps`, and has the rest still to do. Only
    /// what came before decides where a mix has got to, so going through it is the way to any place
    /// in it. It is quick, as only the last few seconds need any sound. `None` if it never gets there.
    ///
    /// Not for the thread that plays sound: it allocates, and takes a while.
    pub fn rehearse(
        sample_rate: f64,
        monitors: [bool; 2],
        steps: &[Step],
        count: usize,
    ) -> Option<Self> {
        let start = || {
            let mut engine = Self::new(sample_rate);
            for (id, on) in DeckId::ALL.into_iter().zip(monitors) {
                engine.apply(Command::Deck(id, DeckCommand::Monitor(on)));
            }
            engine
        };
        // An echo may still be repeating what was heard long ago.
        let mut dry = 0;
        start().go_through(steps, count, |engine, chunk| {
            if !engine.is_echoing() {
                dry = chunk;
            }
            false
        })?;
        let heard = (HEARD_SECONDS * sample_rate) as usize / CHUNK;
        let mut engine = start();
        engine.go_through(steps, count, |_, chunk| chunk + heard >= dry)?;
        Some(engine)
    }

    /// Stops as the last step is done, before going on from there. `None` if it never is.
    fn go_through(
        &mut self,
        steps: &[Step],
        count: usize,
        mut is_heard: impl FnMut(&Self, usize) -> bool,
    ) -> Option<()> {
        let longest = (LONGEST_WAIT_SECONDS * self.sample_rate()) as usize / CHUNK;
        let mut steps = steps.iter();
        let (mut performed, mut since) = (0, 0);
        for chunk in 0.. {
            while !self.score.is_full()
                && let Some(step) = steps.next()
            {
                self.score.add(step.clone());
            }
            self.perform();
            if self.score.performed >= count as u64 {
                return Some(());
            }
            if self.score.performed > performed {
                (performed, since) = (self.score.performed, chunk);
            }
            if chunk - since > longest {
                return None;
            }
            let is_heard = is_heard(self, chunk);
            self.advance(is_heard);
        }
        None
    }
}
