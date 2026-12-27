//! What a few words of the language say, whatever they are said of.

use anyhow::{Context as _, bail, ensure};
use engine::{DeckId, Pace, range};

/// Where a slider goes, how fast, and for how many beats if it does not stay.
pub(super) fn destination(
    words: &[&str],
    has_no_pace: bool,
) -> anyhow::Result<(String, Pace, Option<f64>)> {
    let how = words.iter().position(|word| ["over", "for"].contains(word));
    match (words, how) {
        (["to", value @ ..], None) if has_no_pace => Ok((value.join(" "), Pace::AT_ONCE, None)),
        _ if has_no_pace => bail!("it needs `to` and a value, and nothing else"),
        (["snap", "to", value @ ..], None) => Ok((value.join(" "), Pace::AT_ONCE, None)),
        (["to", ..], Some(at)) => {
            let (value, time) = (words[1..at].join(" "), &words[at + 1..]);
            match words[at] {
                "over" => Ok((value, length(time)?, None)),
                _ => Ok((value, Pace::AT_ONCE, Some(beats(time)?))),
            }
        }
        (["to", ..], None) => bail!("say `over` how long, or `snap to` if it goes at once"),
        _ => bail!("it needs `to` and a value"),
    }
}

/// How many beats to go over again.
pub(super) fn round(words: &[&str]) -> anyhow::Result<f64> {
    let beats = beats(words)?;
    ensure!(
        range::LOOP.contains(&beats),
        "a loop is from 1/32 beat to 16 bars long"
    );
    Ok(beats)
}

/// A length that is not in seconds.
pub(super) fn beats(words: &[&str]) -> anyhow::Result<f64> {
    match length(words)? {
        Pace::Beats(beats) => Ok(beats),
        _ => bail!("this length is in bars or beats"),
    }
}

pub(super) fn deck_named(name: &str) -> Option<DeckId> {
    match name {
        "a" => Some(DeckId::A),
        "b" => Some(DeckId::B),
        _ => None,
    }
}

pub(super) fn is_on(value: &str) -> anyhow::Result<bool> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => bail!("it cannot be {value}"),
    }
}

/// `16 beats`, `1/2 beat`, `4 bars` or `3 seconds`.
pub(super) fn length(words: &[&str]) -> anyhow::Result<Pace> {
    const BEATS_IN_A_BAR: f64 = 4.0;
    let [value, unit] = words else {
        bail!("a length is such as 8 bars, 1/2 beat or 1.5 seconds");
    };
    let value = number(value)?;
    match *unit {
        "beat" | "beats" => Ok(Pace::Beats(value)),
        "bar" | "bars" => Ok(Pace::Beats(value * BEATS_IN_A_BAR)),
        "second" | "seconds" => Ok(Pace::Seconds(value)),
        _ => bail!("a length is in bars, beats or seconds, not {unit}"),
    }
}

/// More than nothing, and perhaps written as a fraction.
fn number(text: &str) -> anyhow::Result<f64> {
    let value = match text.split_once('/') {
        Some((over, under)) => Some((over.parse::<f64>().ok(), under.parse::<f64>().ok()))
            .and_then(|(over, under)| Some(over? / under?)),
        None => text.parse().ok(),
    };
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .with_context(|| format!("{text} is not a length"))
}

/// `2:25`, `2:25.5`, or only seconds.
pub(super) fn clock(text: &str) -> anyhow::Result<f64> {
    let (minutes, seconds) = text.split_once(':').unwrap_or(("0", text));
    let minutes = minutes.parse::<u32>().ok();
    let seconds = seconds.parse::<f64>().ok();
    let seconds = seconds.filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
    let time = minutes.zip(seconds);
    time.map(|(minutes, seconds)| f64::from(minutes) * 60.0 + seconds)
        .with_context(|| format!("{text} is not a place in a track, such as 2:25"))
}

/// `2 bars, 8 times`, as beats and times.
pub(super) fn repeats(words: &[&str]) -> Option<(f64, usize)> {
    let [value, unit, times, "times"] = words else {
        return None;
    };
    let beats = beats(&[value, unit.strip_suffix(',')?]).ok()?;
    let times = times
        .parse()
        .ok()
        .filter(|times| (1..=1_000).contains(times));
    Some(beats).zip(times)
}

/// The title of a section, if a line begins one.
pub(crate) fn section(line: &str) -> Option<&str> {
    quoted(line.strip_prefix("section ")?)
}

pub(super) fn quoted(text: &str) -> Option<&str> {
    let text = text.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!text.is_empty() && !text.contains('"')).then_some(text)
}

/// Everything before a `#` that starts a word, unless it is in quotes.
pub fn without_comment(line: &str) -> &str {
    let starts = |(at, _): &(usize, &str)| {
        let before = &line[..*at];
        let is_quoted = before.matches('"').count() % 2 == 1;
        !is_quoted && (before.is_empty() || before.ends_with(char::is_whitespace))
    };
    let end = line.match_indices('#').find(starts);
    end.map_or(line, |(at, _)| &line[..at])
}
