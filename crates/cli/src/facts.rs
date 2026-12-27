//! What a script can observe, by name.

use crate::e2e;
use anyhow::{Context as _, bail, ensure};
use app::{Control, DeckControl, DjView};
use engine::{DeckId, Frame, Snapshot};
use language::{Holds, Level, Say, Scale, Value};
use std::collections::BTreeMap;

/// What each thing that can be seen shows. What has nothing to show is there without.
pub type Facts = BTreeMap<String, Option<Level>>;

const fn plain(decimals: usize) -> Scale {
    Scale {
        unit: "",
        range: -1e9..=1e9,
        is_signed: false,
        decimals,
        names: &[],
    }
}

static COUNT: Scale = plain(0);
static BPM: Scale = plain(2);
/// In beats.
static PHASE: Scale = plain(4);
static PEAK: Scale = Scale {
    unit: "%",
    ..plain(3)
};
static MILLISECONDS: Scale = Scale {
    unit: "ms",
    ..plain(1)
};

/// What a control shows.
pub fn holds(control: Control) -> Holds {
    match control {
        Control::Deck(_, control) => match control {
            DeckControl::Panel | DeckControl::Cue => Holds::Text,
            DeckControl::Play | DeckControl::Sync | DeckControl::Monitor => Holds::Switch,
            DeckControl::Loop => Holds::Length,
            _ => amount(Control::Deck(DeckId::A, control).scale()),
        },
        Control::PlayAll
        | Control::Follow
        | Control::ResetMix
        | Control::Tab(_)
        | Control::Output(_) => Holds::Text,
        _ => amount(control.scale()),
    }
}

fn amount(scale: Option<&'static Scale>) -> Holds {
    scale.map_or(Holds::Nothing, Holds::Amount)
}

const ON_A_DECK: [(&str, Holds); 5] = [
    ("held", Holds::Switch),
    ("position", Holds::Time),
    ("cue point", Holds::Time),
    ("bpm", Holds::Amount(&BPM)),
    ("loop length", Holds::Length),
];

const OF_ALL: [(&str, Holds); 17] = [
    ("phase error", Holds::Amount(&PHASE)),
    ("selected title", Holds::Text),
    ("shown tab", Holds::Text),
    ("track count", Holds::Amount(&COUNT)),
    ("mix names", Holds::Text),
    ("performing", Holds::Switch),
    ("current line", Holds::Amount(&COUNT)),
    ("window title", Holds::Text),
    ("message", Holds::Text),
    ("peak on main", Holds::Amount(&PEAK)),
    ("gap on main", Holds::Amount(&MILLISECONDS)),
    ("peak on headphones", Holds::Amount(&PEAK)),
    ("delay on headphones", Holds::Amount(&MILLISECONDS)),
    ("redrawing", Holds::Switch),
    ("edited file", Holds::Text),
    ("media state", Holds::Text),
    ("media title", Holds::Text),
];

fn on_deck(name: &str, id: DeckId) -> String {
    format!("{name} on {}", Control::Deck(id, DeckControl::Panel))
}

/// What can be observed besides the controls.
pub fn others() -> impl Iterator<Item = (String, Holds)> {
    let on_decks = DeckId::ALL
        .into_iter()
        .flat_map(|id| ON_A_DECK.map(|(name, holds)| (on_deck(name, id), holds)));
    on_decks.chain(OF_ALL.map(|(name, holds)| (name.into(), holds)))
}

/// What came out of the speakers and headphones.
pub struct Heard<'a> {
    pub main: &'a [Frame],
    pub headphones: &'a [Frame],
    pub sample_rate: f64,
}

pub fn text(text: &str) -> Option<Level> {
    Some(Level::Text(text.to_owned()))
}

/// What a control on screen shows.
fn shown(view: &DjView, control: Control, state: &Snapshot) -> Option<Level> {
    match control {
        Control::Deck(id, DeckControl::Loop) => {
            let looping = state.deck(id).looping;
            return Some(Level::Length(looping.map(|looping| looping.beats)));
        }
        Control::Edge(edge) => {
            let size = f64::from(view.panes().size_at(edge));
            return Some(Level::Amount(size, control.scale()?));
        }
        _ => {}
    }
    if let Some(words) = view.label(control) {
        return text(&words);
    }
    if let Some(on) = control.is_on(state) {
        return Some(Level::Switch(on));
    }
    let scale = control.scale()?;
    let amount = scale.amount(control.fraction(state)?.into());
    Some(Level::Amount(amount, scale))
}

pub fn gather(view: &DjView, heard: &Heard<'_>, is_redrawing: bool) -> Facts {
    let state = view.snapshot();
    let mut facts = Facts::new();
    for control in view.controls() {
        facts.insert(control.to_string(), shown(view, control, state));
    }
    // What is not there has nothing to show either.
    let mut add = |name: String, level: Option<Level>| {
        if level.is_some() {
            facts.insert(name, level);
        }
    };
    for id in DeckId::ALL {
        let deck = state.deck(id);
        let bpm = deck.bpm.map(|bpm| Level::Amount(bpm, &BPM));
        let levels = [
            Some(Level::Switch(deck.held)),
            Some(Level::Time(deck.position)),
            Some(Level::Time(deck.cue)),
            bpm,
            Some(Level::Length(Some(view.loop_beats(id)))),
        ];
        for ((name, _), level) in ON_A_DECK.into_iter().zip(levels) {
            add(on_deck(name, id), level);
        }
    }
    let selected = view.selected().map(|entry| entry.title.as_str());
    let count = |count: usize| Level::Amount(count as f64, &COUNT);
    let amount = |amount: f64, scale| Some(Level::Amount(amount, scale));
    let levels = [
        state.phase_error().and_then(|error| amount(error, &PHASE)),
        selected.and_then(text),
        text(view.tab().title()),
        Some(count(view.tracks())),
        text(&view.mixes().collect::<Vec<_>>().join(", ")),
        Some(Level::Switch(view.is_performing())),
        view.line_now().map(count),
        text(&view.title()),
        text(&view.message()),
        amount(peak(heard.main) * 100.0, &PEAK),
        amount(gap(heard), &MILLISECONDS),
        amount(peak(heard.headphones) * 100.0, &PEAK),
        offset(heard).and_then(|offset| amount(offset, &MILLISECONDS)),
        Some(Level::Switch(is_redrawing)),
    ];
    for ((name, _), level) in OF_ALL.into_iter().zip(levels) {
        add(name.into(), level);
    }
    facts
}

fn peak(sound: &[Frame]) -> f64 {
    f64::from(
        sound
            .iter()
            .flatten()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs())),
    )
}

/// The longest silence in the main output, in milliseconds.
fn gap(heard: &Heard<'_>) -> f64 {
    let mut longest = 0;
    let mut current = 0;
    for frame in heard.main {
        let silent = frame.iter().all(|sample| sample.abs() < 1e-5);
        current = if silent { current + 1 } else { 0 };
        longest = longest.max(current);
    }
    f64::from(longest) * 1_000.0 / heard.sample_rate
}

/// How much later the headphones sound than the speakers, by matching their loudness over time.
fn offset(heard: &Heard<'_>) -> Option<f64> {
    const REACH: i64 = 200;
    let loudness = |sound: &[Frame]| {
        let millisecond = (heard.sample_rate / 1_000.0) as usize;
        let levels = sound
            .chunks_exact(millisecond)
            .map(peak)
            .collect::<Vec<_>>();
        let mean = levels.iter().sum::<f64>() / levels.len().max(1) as f64;
        levels.iter().map(|level| level - mean).collect::<Vec<_>>()
    };
    let (main, cue) = (loudness(heard.main), loudness(heard.headphones));
    let silent = |levels: &[f64]| levels.iter().all(|level| level.abs() < 1e-3);
    if main.len() < 1_000 || silent(&main) || silent(&cue) {
        return None;
    }
    let likeness = |lag: i64| {
        (REACH..main.len() as i64 - REACH)
            .map(|index| main[index as usize] * cue[(index + lag) as usize])
            .sum::<f64>()
    };
    (-REACH..=REACH)
        .map(|lag| (lag, likeness(lag)))
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(lag, _)| lag as f64)
}

/// Checks one of the lines that start with `expect`.
pub fn check(facts: &Facts, say: &Say) -> anyhow::Result<()> {
    let [Value::Control(name), rest @ ..] = say.values.as_slice() else {
        bail!("it says nothing of a control");
    };
    let actual = facts.get(name);
    match say.pattern {
        e2e::EXPECT => ensure!(actual.is_some(), "there is no {name}"),
        e2e::EXPECT_NO => match actual {
            None | Some(None) => {}
            Some(Some(level)) => bail!("{name} is {}", shown_as(level)),
        },
        _ => {
            let [Value::Level(expected), within @ ..] = rest else {
                bail!("it says nothing to expect");
            };
            let actual = actual.and_then(Option::as_ref);
            let actual = actual.with_context(|| format!("there is no {name}"))?;
            let holds = compare(say.pattern, actual, expected, within)?;
            ensure!(holds, "{name} is {}", shown_as(actual));
        }
    }
    Ok(())
}

fn compare(
    pattern: &str,
    actual: &Level,
    expected: &Level,
    within: &[Value],
) -> anyhow::Result<bool> {
    let numbers = || {
        let numbers = number(actual).zip(number(expected));
        numbers.context("it has no more and no less")
    };
    Ok(match (pattern, within) {
        (e2e::EXPECT_NEAR, [Value::Number(within)]) => {
            let (actual, expected) = numbers()?;
            (actual - expected).abs() <= *within
        }
        (e2e::EXPECT_LESS, _) => {
            let (actual, expected) = numbers()?;
            actual < expected
        }
        (e2e::EXPECT_MORE, _) => {
            let (actual, expected) = numbers()?;
            actual > expected
        }
        (e2e::EXPECT_IS | e2e::EXPECT_NOT, _) => {
            // More digits than are shown would never be right, or always.
            let written = expected.to_string();
            let shows = shown_as(expected);
            ensure!(written == shows, "it shows no more than {shows}");
            (shown_as(actual) == written) == (pattern == e2e::EXPECT_IS)
        }
        _ => bail!("there is no such expectation"),
    })
}

fn number(level: &Level) -> Option<f64> {
    match level {
        Level::Amount(amount, _) => Some(*amount),
        Level::Time(seconds) => Some(*seconds),
        Level::Length(beats) => *beats,
        Level::Switch(_) | Level::Text(_) => None,
    }
}

/// To as many digits as there are to see.
fn shown_as(level: &Level) -> String {
    let round = |value: f64, decimals: usize| {
        let whole = 10_f64.powi(decimals as i32);
        // Never less than nothing by nothing.
        (value * whole).round() / whole + 0.0
    };
    match level {
        Level::Amount(amount, scale) => scale.write(round(*amount, scale.decimals)),
        Level::Time(seconds) => Level::Time(round(*seconds, 1)).to_string(),
        level => level.to_string(),
    }
}
