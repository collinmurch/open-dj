use crate::{Options, Script};
use anyhow::{Context as _, ensure};
use app::{Control, KEYMAP, KeyAction};
use engine::DeckId;

/// Uses the interface at random and checks what must always be true. The error is a script that
/// replays the failure.
pub fn fuzz(options: Options, seed: u64, steps: usize) -> anyhow::Result<()> {
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut script = Script::new(options, None)?;
    let setup = [
        "library a-title-far-too-long-to-fit-across-the-width-of-a-single-deck-panel:124:12 two:128:15 three:90:9",
        "key 1",
        "key down",
        "key 0",
    ];
    let mut history = Vec::new();
    for step in 0..steps {
        let line = match setup.get(step) {
            Some(line) => (*line).to_owned(),
            None => random.action(),
        };
        history.push(line.clone());
        script
            .line(&line)
            .and_then(|()| check(&script))
            .with_context(|| format!("seed {seed} broke with:\n{}", history.join("\n")))?;
    }
    Ok(())
}

fn check(script: &Script) -> anyhow::Result<()> {
    let session = script.session();
    let (main, cue) = session.recent_sound();
    let loudest = main
        .iter()
        .chain(cue)
        .flatten()
        .fold(0.0f32, |peak, sample| {
            if sample.is_finite() {
                peak.max(sample.abs())
            } else {
                f32::INFINITY
            }
        });
    ensure!(loudest < 40.0, "sound reached {loudest}");

    let state = session.read(|view| *view.snapshot())?;
    for deck in &state.decks {
        ensure!(deck.position.is_finite(), "lost the playhead");
        ensure!(deck.position <= deck.duration, "played past the end");
        ensure!(
            (0.01..10.0).contains(&deck.tempo),
            "speed became {}",
            deck.tempo
        );
    }
    let synced = DeckId::ALL.map(|id| state.deck(id).synced);
    ensure!(synced != [true, true], "both decks follow each other");
    for control in Control::all() {
        let bounds = session.bounds(control)?;
        ensure!(
            f32::from(bounds.size.width) >= 6.0 && f32::from(bounds.size.height) >= 6.0,
            "{control} is too small to use"
        );
    }
    Ok(())
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn action(&mut self) -> String {
        let controls = Control::all().collect::<Vec<_>>();
        let control = controls[self.below(controls.len())];
        let (key, action) = KEYMAP[self.below(KEYMAP.len())];
        let tenths = self.below(11) as f64 / 10.0;
        match self.below(4) {
            0 => format!("wait {tenths}"),
            1 if control.resting_fraction().is_some() => format!("drag {control} {tenths}"),
            1 => format!("click {control}"),
            _ if action == KeyAction::OpenFolder => "wait 0.1".into(),
            2 if matches!(action, KeyAction::Nudge(..)) => format!("hold {key} {tenths}"),
            _ => format!("key {key}"),
        }
    }
}
