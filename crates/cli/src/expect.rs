//! Whether what a script expects is so.

use crate::{
    e2e,
    facts::{self, Facts},
};
use anyhow::{Context as _, bail, ensure};
use app::Control;
use language::{Holds, Level, Say, Value};

/// Checks one of the lines that start with `expect`.
pub fn check(facts: &Facts, say: &Say) -> anyhow::Result<()> {
    let [Value::Control(name), rest @ ..] = say.values.as_slice() else {
        bail!("it says nothing of a control");
    };
    let actual = facts.get(name);
    match say.pattern {
        e2e::EXPECT => ensure!(is_there(name, actual), "there is no {name}"),
        e2e::EXPECT_NO => match actual.and_then(Option::as_ref) {
            Some(level) => bail!("{name} is {}", shown_as(level)),
            None => ensure!(!is_there(name, actual), "{name} is there"),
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

/// What could show something has to.
fn is_there(name: &str, actual: Option<&Option<Level>>) -> bool {
    let shows_nothing = |control| matches!(facts::holds(control), Holds::Nothing);
    match actual {
        Some(None) => name.parse::<Control>().is_ok_and(shows_nothing),
        actual => actual.is_some(),
    }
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
