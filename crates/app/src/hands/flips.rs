//! Flips: a slider sent away from where it rests, and brought back, by a key alone.

use crate::{Control, DeckControl, DjView};
use gpui::Context;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub(super) struct Flips {
    /// Where fingers last left the sliders that have no one place to be sent.
    left: Vec<(Control, f32)>,
    /// Flips just undone: where to, and when. The engine may not have reported them yet.
    undone: Vec<(Control, f32, Instant)>,
}

impl Flips {
    /// Remembers where fingers left a slider, if a flip should send it there.
    pub(super) fn leave(&mut self, control: Control, fraction: f32) {
        let is_remembered = matches!(
            control,
            Control::Deck(_, DeckControl::Filter | DeckControl::Key)
        );
        let is_resting = control
            .resting_fraction()
            .is_some_and(|rest| is_at(fraction, rest));
        if is_remembered && !is_resting {
            self.left.retain(|(one, _)| *one != control);
            self.left.push((control, fraction));
        }
    }

    /// Where a flip sends a slider.
    fn away(&self, control: Control) -> Option<f32> {
        let left = self.left.iter().find(|(one, _)| *one == control);
        control
            .away_fraction()
            .or_else(|| left.map(|(_, fraction)| *fraction))
    }
}

impl DjView {
    pub(crate) fn can_flip(&self, control: Control) -> bool {
        self.hands.flips.away(control).is_some()
    }

    /// Flips a slider until `flip_back`. Returns where it was.
    pub(crate) fn flip_for_now(&mut self, control: Control, cx: &mut Context<Self>) -> Option<f32> {
        const UNREPORTED: Duration = Duration::from_millis(100);

        let now = cx.background_executor().now();
        let flips = &mut self.hands.flips;
        flips.undone.retain(|(_, _, at)| now - *at < UNREPORTED);
        let undone = flips.undone.iter().rfind(|(one, ..)| *one == control);
        let from = undone.map(|(_, fraction, _)| *fraction);
        let from = from.or_else(|| control.fraction(&self.snapshot))?;
        let (away, rest) = flips.away(control).zip(control.resting_fraction())?;
        self.slide(control, if is_at(from, away) { rest } else { away }, cx);
        Some(from)
    }

    pub(crate) fn flip_back(&mut self, control: Control, to: f32, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.hands.flips.undone.push((control, to, now));
        self.slide(control, to, cx);
    }

    /// Sends a slider at rest away, and one that is away to rest, both at once. Eases any other to
    /// rest, and those without one place to be sent.
    pub(crate) fn flip(&mut self, control: Control, cx: &mut Context<Self>) {
        let from = control.fraction(&self.snapshot);
        let ends = control.away_fraction().zip(control.resting_fraction());
        match from.zip(ends) {
            Some((from, (away, rest))) if is_at(from, rest) => self.slide(control, away, cx),
            Some((from, (away, rest))) if is_at(from, away) => self.slide(control, rest, cx),
            _ => self.rest(control, cx),
        }
    }
}

/// Whether a slider is where it was sent, allowing for rounding.
fn is_at(fraction: f32, place: f32) -> bool {
    (fraction - place).abs() < 1e-3
}
