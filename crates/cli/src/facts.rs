//! What a script can observe, by name.

use anyhow::{Context as _, bail};
use app::{Control, DeckControl, DjView};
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

/// What came out of the speakers and headphones.
pub struct Heard<'a> {
    pub main: &'a [Frame],
    pub headphones: &'a [Frame],
    pub sample_rate: f64,
}

pub fn gather(view: &DjView, heard: &Heard<'_>, is_redrawing: bool) -> Facts {
    let state = view.snapshot();
    let mut facts = Facts::new();
    let mut add = |name: String, fact: Fact| {
        facts.insert(name, fact);
    };
    for (id, name) in DeckId::ALL.into_iter().zip(["a", "b"]) {
        let deck = state.deck(id);
        add(format!("{name}.held"), deck.held.into());
        add(format!("{name}.position"), deck.position.into());
        add(format!("{name}.duration"), deck.duration.into());
        add(format!("{name}.cue_point"), deck.cue.into());
        add(format!("{name}.beat"), deck.beat.into());
        add(format!("{name}.bpm"), deck.bpm.into());
        add(format!("{name}.speed"), deck.tempo.into());
        add(format!("{name}.loop_length"), view.loop_beats(id).into());
    }
    for control in view.controls() {
        let shown = match control {
            Control::Deck(id, DeckControl::Loop) => {
                let looping = state.deck(id).looping;
                looping.map(|looping| looping.beats).into()
            }
            Control::Edge(edge) => f64::from(view.panes().size_at(edge)).into(),
            _ => match (view.label(control), control.is_on(state)) {
                (Some(words), _) => words.as_ref().into(),
                (None, Some(on)) => on.into(),
                (None, None) => control.fraction(state).map(f64::from).into(),
            },
        };
        add(control.to_string(), shown);
    }
    add("phase_error".into(), state.phase_error().into());
    let selected = view.selected().map(|entry| entry.title.as_str());
    add("selected".into(), selected.into());
    add("tab".into(), view.tab().title().into());
    add("tracks".into(), (view.tracks() as f64).into());
    let mixes = view.mixes().collect::<Vec<_>>().join(", ");
    add("mixes".into(), mixes.as_str().into());
    add("performing".into(), view.is_performing().into());
    add(
        "line".into(),
        view.line_now().map(|line| line as f64).into(),
    );
    add("title".into(), view.title().as_ref().into());
    add("message".into(), view.message().as_ref().into());
    add("main.peak".into(), peak(heard.main).into());
    add("main.gap_ms".into(), gap(heard).into());
    add("headphones.peak".into(), peak(heard.headphones).into());
    add("heard.offset_ms".into(), offset(heard).into());
    add("redrawing".into(), is_redrawing.into());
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

/// Checks `<fact> <operator> <value>`, or `<fact> ~ <value> <tolerance>`.
pub fn check(facts: &Facts, expectation: &str) -> anyhow::Result<()> {
    let mut words = expectation.splitn(3, ' ');
    let (Some(name), Some(operator), Some(rest)) = (words.next(), words.next(), words.next())
    else {
        bail!("expectations look like: a.play == true");
    };
    let actual = match facts.get(name) {
        Some(fact) => fact,
        None if name.parse::<Control>().is_ok() => &Fact::None,
        None => bail!("no fact named {name:?}; `state` lists them"),
    };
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
