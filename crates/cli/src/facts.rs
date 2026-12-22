//! What a script can observe, by name.

use anyhow::{Context as _, bail};
use app::{Control, DjView};
use engine::{DeckId, Frame};
use std::{collections::BTreeMap, fmt};

#[derive(Clone, Debug, PartialEq)]
pub enum Fact {
    None,
    Bool(bool),
    Number(f64),
    Text(String),
}

impl Fact {
    fn parse(text: &str) -> Self {
        match (text, text.parse()) {
            ("none", _) => Self::None,
            ("true", _) => Self::Bool(true),
            ("false", _) => Self::Bool(false),
            (_, Ok(number)) => Self::Number(number),
            _ => Self::Text(text.trim_matches('"').to_owned()),
        }
    }
}

impl<T: Into<Fact>> From<Option<T>> for Fact {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::None, Into::into)
    }
}

impl From<bool> for Fact {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<f64> for Fact {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<&str> for Fact {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl fmt::Display for Fact {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => formatter.write_str("none"),
            Self::Bool(value) => write!(formatter, "{value}"),
            Self::Number(value) => write!(formatter, "{}", (value * 1e6).round() / 1e6),
            Self::Text(value) => write!(formatter, "{value:?}"),
        }
    }
}

pub type Facts = BTreeMap<String, Fact>;

/// `main` and `cue` are the sound from the most recent wait.
pub fn gather(view: &DjView, main: &[Frame], cue: &[Frame], sample_rate: f64) -> Facts {
    let state = view.snapshot();
    let mut facts = Facts::new();
    let mut add = |name: String, fact: Fact| {
        facts.insert(name, fact);
    };
    for (id, name) in DeckId::ALL.into_iter().zip(["a", "b"]) {
        let deck = state.deck(id);
        let title = view
            .entries()
            .iter()
            .find(|entry| Some(entry.id) == deck.track)
            .map(|entry| entry.title.as_str());
        add(format!("{name}.track"), title.into());
        add(format!("{name}.playing"), deck.playing.into());
        add(format!("{name}.synced"), deck.synced.into());
        add(format!("{name}.monitored"), deck.monitor.into());
        add(format!("{name}.position"), deck.position.into());
        add(format!("{name}.duration"), deck.duration.into());
        add(format!("{name}.cue_point"), deck.cue.into());
        add(format!("{name}.beat"), deck.beat.into());
        add(format!("{name}.bpm"), deck.bpm.into());
        add(format!("{name}.speed"), deck.tempo.into());
    }
    for control in Control::all() {
        if let Some(fraction) = control.fraction(state) {
            add(control.to_string(), f64::from(fraction).into());
        }
    }
    add("phase_error".into(), state.phase_error().into());
    add("library.rows".into(), (view.entries().len() as f64).into());
    let selected = view.entries().get(view.selected());
    let selected = selected.map(|entry| entry.title.as_str());
    add("library.selected".into(), selected.into());
    add("loading".into(), view.is_loading().into());
    add("status".into(), view.status().into());
    add("main.peak".into(), peak(main).into());
    add("cue.peak".into(), peak(cue).into());
    add(
        "heard.offset_ms".into(),
        offset(main, cue, sample_rate).into(),
    );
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

/// How much later `cue` sounds than `main`, by matching their loudness over time.
fn offset(main: &[Frame], cue: &[Frame], sample_rate: f64) -> Option<f64> {
    const REACH: i64 = 200;
    let loudness = |sound: &[Frame]| {
        let millisecond = (sample_rate / 1_000.0) as usize;
        let levels = sound
            .chunks_exact(millisecond)
            .map(peak)
            .collect::<Vec<_>>();
        let mean = levels.iter().sum::<f64>() / levels.len().max(1) as f64;
        levels.iter().map(|level| level - mean).collect::<Vec<_>>()
    };
    let (main, cue) = (loudness(main), loudness(cue));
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

/// Checks `<fact> <operator> <value>`, or `<fact> ~ <value> <tolerance>`.
pub fn check(facts: &Facts, expectation: &str) -> anyhow::Result<()> {
    let mut words = expectation.splitn(3, ' ');
    let (Some(name), Some(operator), Some(rest)) = (words.next(), words.next(), words.next())
    else {
        bail!("expectations look like: a.playing == true");
    };
    let actual = facts
        .get(name)
        .with_context(|| format!("no fact named {name:?}; `state` lists them"))?;
    let number = |fact: &Fact| match fact {
        Fact::Number(value) => Ok(*value),
        other => bail!("{name} is {other}, not a number"),
    };
    let holds = match operator {
        "==" => *actual == Fact::parse(rest),
        "!=" => *actual != Fact::parse(rest),
        "<" => number(actual)? < rest.parse()?,
        ">" => number(actual)? > rest.parse()?,
        "~" => {
            let (value, tolerance) = rest.split_once(' ').context("`~` needs a tolerance")?;
            (number(actual)? - value.parse::<f64>()?).abs() <= tolerance.parse()?
        }
        _ => bail!("unknown operator {operator:?}; use == != < > ~"),
    };
    if !holds {
        bail!("expected {expectation}, but {name} is {actual}");
    }
    Ok(())
}
