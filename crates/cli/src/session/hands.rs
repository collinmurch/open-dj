//! What a user does with the keyboard, the mouse and the trackpad.

use super::{FRAMES_PER_SECOND, Session};
use anyhow::{Context as _, bail, ensure};
use app::{Control, KEYMAP};
use desktop::MediaKey;
use gpui::{
    ExternalPaths, FileDropEvent, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta,
    ScrollEvent, ScrollSource, TouchPhase, point, px,
};
use language::Level;
use std::{mem, path::PathBuf};

impl Session {
    pub fn key_down(&mut self, key: &str) -> anyhow::Result<()> {
        let (with, key) = split(key);
        let keystroke = self.keystroke(with, key)?;
        for key in with.into_iter().chain([key]) {
            self.reach.press(key)?;
        }
        let Some(keystroke) = keystroke else {
            return Ok(());
        };
        self.input(PlatformInput::KeyDown(KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        }))
    }

    pub fn key_up(&mut self, key: &str) -> anyhow::Result<()> {
        let (with, key) = split(key);
        let keystroke = self.keystroke(with, key)?;
        for key in with.into_iter().chain([key]) {
            self.reach.lift(key);
        }
        let Some(keystroke) = keystroke else {
            return Ok(());
        };
        self.input(PlatformInput::KeyUp(KeyUpEvent { keystroke }))
    }

    /// What macOS reports for a key, along with whatever else is down. It reports shift and option
    /// only with others.
    fn keystroke(&self, with: Option<&str>, key: &str) -> anyhow::Result<Option<Keystroke>> {
        if MODIFIERS.contains(&key) {
            return Ok(None);
        }
        let has = |modifier| with == Some(modifier) || self.reach.is_down(modifier);
        let (shift, alt) = (has("shift"), has("alt"));
        let (name, _) = KEYMAP
            .iter()
            .find(|(bound, _)| *bound == key)
            .with_context(|| {
                format!("{key:?} is not bound to anything; `dj map` lists the keys")
            })?;
        let symbol = match *name {
            "1" => Some("!"),
            "2" => Some("@"),
            "3" => Some("#"),
            "4" => Some("$"),
            "5" => Some("%"),
            _ => None,
        };
        let mut stroke = Keystroke::parse(symbol.filter(|_| shift).unwrap_or(name))?;
        stroke.modifiers.shift = shift && symbol.is_none();
        stroke.modifiers.alt = alt;
        Ok(Some(stroke))
    }

    pub fn hover(&mut self, control: Control) -> anyhow::Result<()> {
        let target = self.bounds(control)?.center();
        self.move_to(target)
    }

    pub fn click(&mut self, control: Control, count: usize) -> anyhow::Result<()> {
        self.hover(control)?;
        for count in 1..=count {
            self.press(count)?;
            self.lift(count)?;
        }
        Ok(())
    }

    pub fn right_click(&mut self, control: Control) -> anyhow::Result<()> {
        self.hover(control)?;
        self.input(self.mouse_down(MouseButton::Right, 1))?;
        self.input(self.mouse_up(MouseButton::Right, 1))
    }

    /// Presses the mouse button on a control without releasing it.
    pub fn grab(&mut self, control: Control) -> anyhow::Result<()> {
        self.hover(control)?;
        self.press(1)
    }

    pub fn release(&mut self) -> anyhow::Result<()> {
        if mem::take(&mut self.is_bringing) {
            let position = self.pointer;
            return self.input(PlatformInput::FileDrop(FileDropEvent::Submit { position }));
        }
        ensure!(self.pressed, "nothing is held");
        self.lift(1)
    }

    /// Drags a file from another app onto a control, without dropping it.
    pub fn bring_file(&mut self, path: PathBuf, control: Control) -> anyhow::Result<()> {
        let position = self.bounds(control)?.center();
        self.pointer = position;
        let paths = ExternalPaths([path].into_iter().collect());
        for event in [
            FileDropEvent::Entered { position, paths },
            FileDropEvent::Pending { position },
        ] {
            self.input(PlatformInput::FileDrop(event))?;
        }
        self.is_bringing = true;
        Ok(())
    }

    pub fn press_media_key(&mut self, key: MediaKey) -> anyhow::Result<()> {
        self.desk.press(key);
        self.settle()
    }

    /// Moves the pointer steadily while time passes.
    pub fn move_by(&mut self, (right, up): (f32, f32), seconds: f64) -> anyhow::Result<()> {
        self.recent = self.main.len();
        let steps = (seconds * f64::from(FRAMES_PER_SECOND)).round().max(1.0) as u16;
        for _ in 0..steps {
            let step = point(px(right / f32::from(steps)), px(-up / f32::from(steps)));
            self.move_to(self.pointer + step)?;
        }
        Ok(())
    }

    /// Slides two fingers on the trackpad and lifts them, unless they stay. Coasts afterwards, like
    /// a real one.
    pub fn swipe(
        &mut self,
        (right, up): (f32, f32),
        seconds: f64,
        shift: bool,
        stays: bool,
    ) -> anyhow::Result<()> {
        const COASTING: u16 = 5;
        ensure!(
            !self.pressed && !self.reach.has_right_hand(),
            "the right hand is not on the trackpad"
        );
        let shift = shift || self.reach.is_down("shift");
        self.recent = self.main.len();
        let steps = (seconds * f64::from(FRAMES_PER_SECOND)).round().max(1.0) as u16;
        let step = point(px(right / f32::from(steps)), px(-up / f32::from(steps)));
        let was_touching = mem::replace(&mut self.is_touching, stays);
        let mut scroll = |delta, touch_phase| {
            self.input(PlatformInput::Scroll(ScrollEvent {
                position: self.pointer,
                delta: ScrollDelta::Pixels(delta),
                modifiers: Modifiers {
                    shift,
                    ..Modifiers::default()
                },
                touch_phase,
                source: ScrollSource::Pointer,
            }))
        };
        if !was_touching {
            scroll(Point::default(), TouchPhase::Started)?;
        }
        (0..steps).try_for_each(|_| scroll(step, TouchPhase::Moved))?;
        if stays {
            return Ok(());
        }
        scroll(Point::default(), TouchPhase::Ended)?;
        (0..COASTING).try_for_each(|_| scroll(step, TouchPhase::Moved))
    }

    /// Drags a slider's handle in a few steps, to where it shows `level`.
    pub fn slide(&mut self, control: Control, level: &Level) -> anyhow::Result<()> {
        let Level::Amount(amount, scale) = level else {
            bail!("{control} does not slide");
        };
        let fraction = scale.fraction(*amount) as f32;
        self.bounds(control)?;
        let start = self
            .read(|view| control.fraction(view.snapshot()))?
            .with_context(|| format!("{control} does not slide"))?;
        let at = |session: &Self, fraction: f32| {
            session
                .read(|view| view.point_on(control, fraction))?
                .with_context(|| format!("{control} is not on screen"))
        };
        let handle = at(self, start)?;
        self.move_to(handle)?;
        self.press(1)?;
        for step in 1..=4u8 {
            let target = at(self, start + (fraction - start) * f32::from(step) / 4.0)?;
            self.move_to(target)?;
        }
        self.release()
    }

    fn move_to(&mut self, position: Point<Pixels>) -> anyhow::Result<()> {
        self.pointer = position;
        self.input(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: self.pressed.then_some(MouseButton::Left),
            modifiers: Modifiers::default(),
        }))
    }

    fn press(&mut self, click_count: usize) -> anyhow::Result<()> {
        self.pressed = true;
        self.input(self.mouse_down(MouseButton::Left, click_count))
    }

    fn lift(&mut self, click_count: usize) -> anyhow::Result<()> {
        self.pressed = false;
        self.input(self.mouse_up(MouseButton::Left, click_count))
    }

    fn mouse_down(&self, button: MouseButton, click_count: usize) -> PlatformInput {
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position: self.pointer,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        })
    }

    fn mouse_up(&self, button: MouseButton, click_count: usize) -> PlatformInput {
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position: self.pointer,
            modifiers: Modifiers::default(),
            click_count,
        })
    }

    fn input(&mut self, event: PlatformInput) -> anyhow::Result<()> {
        self.cx.update_window(self.window.into(), |_, window, cx| {
            window.dispatch_event(event, cx);
        })?;
        self.settle()
    }
}

const MODIFIERS: [&str; 2] = ["shift", "alt"];

/// A key, and what `shift-` or `alt-` before it holds.
fn split(key: &str) -> (Option<&str>, &str) {
    match key.split_once('-') {
        Some((with, key)) if MODIFIERS.contains(&with) => (Some(with), key),
        _ => (None, key),
    }
}
