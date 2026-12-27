use crate::Script;
use anyhow::{Context as _, ensure};
use app::{CHORDS, Control, DeckControl, Edge, KEYMAP};
use engine::DeckId;
use std::path::PathBuf;

/// Uses the interface at random and checks what must always be true. The error is a script that
/// replays the failure.
pub fn fuzz(output: PathBuf, seed: u64, steps: usize) -> anyhow::Result<()> {
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut script = Script::new(output, None)?;
    let setup = [
        "library a-title-far-too-long-to-fit-across-the-width-of-a-single-deck-panel:124:12 two:128:15 three:90:9",
        "press tab\nkey q\nlift tab",
        "key down",
        "press tab\nkey a\nlift tab",
    ];
    let mut history = Vec::new();
    for step in 0..steps {
        let line = match setup.get(step) {
            Some(line) => (*line).to_owned(),
            None => {
                let session = script.session();
                random.action(
                    |control| session.bounds(control).is_ok(),
                    |control| matches!(session.read(|view| view.is_closed(control)), Ok(false)),
                )
            }
        };
        history.push(line.clone());
        line.lines()
            .try_for_each(|line| script.line(line))
            .and_then(|()| check(&script))
            .with_context(|| format!("seed {seed} broke with:\n{}", history.join("\n")))?;
    }
    script.session_mut().save_recordings()
}

fn check(script: &Script) -> anyhow::Result<()> {
    let session = script.session();
    let heard = session.heard();
    let loudest =
        heard
            .main
            .iter()
            .chain(heard.headphones)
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
        // These scroll away with the row they are on.
        if matches!(
            control,
            Control::Deck(_, DeckControl::Load) | Control::PlayMix | Control::EditMix
        ) {
            continue;
        }
        if session.read(|view| view.is_closed(control))? {
            continue;
        }
        let bounds = session.bounds(control)?;
        ensure!(
            f32::from(bounds.size.width) >= 6.0 && f32::from(bounds.size.height) >= 6.0,
            "{control} is too small to use"
        );
    }
    Ok(())
}

const RARE: [&str; 8] = [
    "unplug Speakers\nwait 2.1\nplug Speakers",
    "hover a.overview",
    "restart",
    "media play_pause",
    "choose View > Music",
    "resize 1152 640",
    "resize 1280 800",
    "resize 1728 1080",
];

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

    /// What is on a panel that is closing is on screen, but does not stay for long enough to be dragged.
    fn action(
        &mut self,
        on_screen: impl Fn(Control) -> bool,
        stays: impl Fn(Control) -> bool,
    ) -> String {
        let controls = Control::all()
            .filter(|control| on_screen(*control))
            .collect::<Vec<_>>();
        let control = controls[self.below(controls.len())];
        let (key, _) = KEYMAP[self.below(KEYMAP.len())];
        let tenths = self.below(11) as f64 / 10.0;
        let deck = DeckId::ALL[self.below(2)];
        let waveform = Control::Deck(deck, DeckControl::Waveform);
        let panel = Control::Deck(deck, DeckControl::Panel);
        let row = Control::Row(self.below(3));
        let edge = Control::Edge(Edge::ALL[self.below(Edge::ALL.len())]);
        let distance = self.below(801) as i64 - 400;
        match self.below(11) {
            0 => format!("wait {tenths}"),
            1 if control.resting_fraction().is_some() && stays(control) => {
                format!("drag {control} {tenths}")
            }
            1 => format!("click {control}"),
            2 if on_screen(waveform) => {
                format!("grab {waveform}\nmove {distance} 0 {tenths}\nrelease")
            }
            3 if on_screen(row) => format!("grab {row}\nhover {panel}\nrelease"),
            4 => RARE[self.below(RARE.len())].into(),
            6 => {
                let up = self.below(801) as i64 - 400;
                format!("press {key}\nswipe {distance} {up} {tenths}\nlift {key}")
            }
            7 => {
                let (held, key, _) = CHORDS[self.below(CHORDS.len())];
                format!("press {held}\nkey {key}\nlift {held}")
            }
            9 if on_screen(edge) => {
                let up = self.below(801) as i64 - 400;
                format!("grab {edge}\nmove {distance} {up} {tenths}\nrelease")
            }
            8 => format!("key shift-{key}"),
            5 => format!("hold {key} {tenths}"),
            _ => format!("key {key}"),
        }
    }
}
