//! What stands for something in a line: how it is read, and the one way that it is written.
//!
//! Reading is lenient, as whoever reads a line then compares it with how its values are written.

use crate::package::{Holds, Scale, Thing};
use std::fmt;

pub(crate) const BEATS_IN_A_BAR: f64 = 4.0;
const MOST_BARS: f64 = 1_000.0;
const MOST_SECONDS: f64 = 3_600.0;
/// The smallest part of a beat.
const SMALLEST: u32 = 32;
/// How far off a length may be from the part of a beat that it is.
const EXACTLY: f64 = 1e-9;
/// How far off lengths may be that should add up, such as thirds of a beat.
pub(crate) const NEARLY: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// In beats.
    Length(f64),
    Seconds(f64),
    /// A place in a track, in seconds.
    Time(f64),
    Number(f64),
    Text(String),
    /// Which deck, from 0.
    Deck(usize),
    /// A name that is new here, or of a mark in the song that the line is about.
    Name(String),
    /// A mark, and the song it is in.
    Mark(String, String),
    /// The name of a thing.
    Control(String),
    /// What the control before it holds.
    Level(Level),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Level {
    /// Written as the scale says.
    Amount(f64, &'static Scale),
    Switch(bool),
    /// In beats, or off.
    Length(Option<f64>),
    Time(f64),
    Text(String),
}

/// So that what it holds can be compared.
impl PartialEq for Scale {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length(beats) => formatter.write_str(&written_length(*beats)),
            Self::Seconds(seconds) => write!(formatter, "{}", counted(*seconds, "second")),
            Self::Time(seconds) => formatter.write_str(&written_time(*seconds)),
            Self::Number(number) => write!(formatter, "{number}"),
            Self::Text(text) => write!(formatter, "\"{text}\""),
            Self::Deck(deck) => formatter.write_str(["a", "b"][*deck]),
            Self::Name(name) | Self::Control(name) => formatter.write_str(name),
            Self::Mark(song, mark) => write!(formatter, "{song}.{mark}"),
            Self::Level(level) => write!(formatter, "{level}"),
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Amount(amount, scale) => formatter.write_str(&scale.write(*amount)),
            Self::Switch(is_on) => formatter.write_str(if *is_on { "on" } else { "off" }),
            Self::Length(None) => formatter.write_str("off"),
            Self::Length(Some(beats)) => formatter.write_str(&written_length(*beats)),
            Self::Time(seconds) => formatter.write_str(&written_time(*seconds)),
            Self::Text(text) => write!(formatter, "\"{text}\""),
        }
    }
}

/// What a kind of value is read from: the words that are left, of which it takes some.
type Read<T> = Result<(T, usize), String>;

/// Some bars or beats, or also seconds.
pub(crate) fn duration(words: &[&str], has_seconds: bool) -> Read<Value> {
    let what = match has_seconds {
        true => "such as 1.5 seconds, 8 bars or 1/2 beat",
        false => "in bars or beats, such as 8 bars or 1/2 beat",
    };
    let wrong = || format!("a length is {what}");
    let [value, unit, ..] = words else {
        return Err(wrong());
    };
    let value = match value.split_once('/') {
        Some((over, under)) => plain_number(over)
            .zip(plain_number(under))
            .map(|(over, under)| over / under),
        None => plain_number(value),
    };
    let value = value
        .filter(|value| *value > 0.0 && value.is_finite())
        .ok_or_else(wrong)?;
    let beats = match *unit {
        "beat" | "beats" => value,
        "bar" | "bars" => value * BEATS_IN_A_BAR,
        "second" | "seconds" if has_seconds => {
            let is_short = value <= MOST_SECONDS;
            return is_short
                .then_some((Value::Seconds(value), 2))
                .ok_or_else(|| format!("at most {MOST_SECONDS} seconds go by at once"));
        }
        _ => return Err(wrong()),
    };
    if beats > MOST_BARS * BEATS_IN_A_BAR {
        return Err(format!("a length is at most {MOST_BARS} bars"));
    }
    let (over, under) = fraction(beats)
        .ok_or_else(|| format!("the smallest part of a beat is 1/{SMALLEST} beat"))?;
    Ok((Value::Length(f64::from(over) / f64::from(under)), 2))
}

/// In the lowest terms.
fn fraction(beats: f64) -> Option<(u32, u32)> {
    (1..=SMALLEST).find_map(|under| {
        let over = beats * f64::from(under);
        let is_whole = (over - over.round()).abs() < EXACTLY && over.round() >= 1.0;
        is_whole.then_some((over.round() as u32, under))
    })
}

/// In bars if they are whole.
fn written_length(beats: f64) -> String {
    let bars = beats / BEATS_IN_A_BAR;
    match fraction(beats) {
        _ if bars.fract() == 0.0 => counted(bars, "bar"),
        Some((over, under)) if under > 1 => {
            let s = if over > under { "s" } else { "" };
            format!("{over}/{under} beat{s}")
        }
        _ => counted(beats, "beat"),
    }
}

fn counted(count: f64, unit: &str) -> String {
    let s = if count == 1.0 { "" } else { "s" };
    format!("{count} {unit}{s}")
}

/// `2:25`, or `2:25.5`.
pub(crate) fn time(word: &str) -> Result<f64, String> {
    let seconds = word.split_once(':').and_then(|(minutes, seconds)| {
        let minutes = minutes.parse::<u16>().ok()?;
        let seconds = plain_number(seconds).filter(|seconds| *seconds < 60.0)?;
        Some(f64::from(minutes) * 60.0 + seconds)
    });
    let seconds = seconds.ok_or("a place in a track is such as 2:25 or 0:07.5")?;
    Ok(milliseconds(seconds) as f64 / 1_000.0)
}

fn milliseconds(seconds: f64) -> u64 {
    (seconds * 1_000.0).round() as u64
}

fn written_time(seconds: f64) -> String {
    let all = milliseconds(seconds);
    let (minutes, seconds, rest) = (all / 60_000, all / 1_000 % 60, all % 1_000);
    let rest = format!(".{rest:03}");
    let rest = rest.trim_end_matches('0').trim_end_matches('.');
    format!("{minutes}:{seconds:02}{rest}")
}

/// What a sign and digits come to, and nothing that only a computer calls a number.
pub(crate) fn number(word: &str) -> Option<f64> {
    let digits = word.strip_prefix(['+', '-']).unwrap_or(word);
    let size = plain_number(digits)?;
    // Never less than nothing by nothing.
    Some(if word.starts_with('-') {
        0.0 - size
    } else {
        size
    })
}

fn plain_number(digits: &str) -> Option<f64> {
    let is_plain = |byte: u8| byte.is_ascii_digit() || byte == b'.';
    let is_plain = digits.bytes().all(is_plain) && digits.starts_with(|c: char| c.is_ascii_digit());
    let number = is_plain.then(|| digits.parse::<f64>().ok()).flatten();
    number.filter(|number| number.is_finite())
}

pub(crate) fn deck(word: &str) -> Result<usize, String> {
    let deck = ["a", "b"].iter().position(|deck| *deck == word);
    deck.ok_or_else(|| "the decks are a and b".into())
}

/// What is in quotes.
pub(crate) fn text(word: &str, what: &str) -> Result<String, String> {
    let inside = word
        .strip_prefix('"')
        .and_then(|word| word.strip_suffix('"'));
    let inside = inside.ok_or_else(|| format!("{what} is in double quotes"))?;
    Ok(inside.to_owned())
}

/// What a thing holds.
pub(crate) fn level(words: &[&str], thing: &Thing) -> Read<Level> {
    let name = &thing.name;
    let word = words.first().copied().unwrap_or_default();
    match thing.holds {
        Holds::Nothing => Err(format!("{name} holds nothing to go by")),
        Holds::Amount(scale) => amount(words, name, scale),
        Holds::Switch => match word {
            "on" => Ok((Level::Switch(true), 1)),
            "off" => Ok((Level::Switch(false), 1)),
            _ => Err(format!("{name} is on or off")),
        },
        Holds::Length if word == "off" => Ok((Level::Length(None), 1)),
        Holds::Length => {
            let (length, used) = duration(words, false)
                .map_err(|problem| format!("{name} is off, or a length. {problem}"))?;
            let Value::Length(beats) = length else {
                unreachable!("seconds were not asked for")
            };
            Ok((Level::Length(Some(beats)), used))
        }
        Holds::Time => Ok((Level::Time(time(word)?), 1)),
        Holds::Text => Ok((Level::Text(text(word, name)?), 1)),
    }
}

fn amount(words: &[&str], name: &str, scale: &'static Scale) -> Read<Level> {
    let wrong = || format!("{name} can be {}", scale.describe());
    let word = words.first().ok_or_else(wrong)?;
    if let Some((_, amount)) = scale.names.iter().find(|(name, _)| name == word) {
        return Ok((Level::Amount(*amount, scale), 1));
    }
    let is_digit = |c: char| c.is_ascii_digit() || "+-.".contains(c);
    let (digits, unit) = word.split_at(word.find(|c| !is_digit(c)).unwrap_or(word.len()));
    let (unit, used) = match scale.unit.strip_prefix(' ') {
        // It may also be of one.
        Some(own) if unit.is_empty() => match words.get(1) {
            Some(word) if own.strip_suffix('s').is_some_and(|one| one == *word) => (scale.unit, 2),
            Some(word) if *word == own => (scale.unit, 2),
            _ => return Err(wrong()),
        },
        _ => (unit, 1),
    };
    let amount = number(digits).filter(|amount| unit == scale.unit && scale.range.contains(amount));
    let amount = amount.ok_or_else(wrong)?;
    Ok((Level::Amount(amount, scale), used))
}
