//! The text of a mix, following along as it is performed.

use crate::{
    Control, DjView,
    language::{Line, section, without_comment},
    performance::Performance,
    theme,
    widgets::{number, panel},
};
use gpui::{
    Context, FontWeight, MouseButton, ScrollStrategy, SharedString, Task, UniformListScrollHandle,
    div, prelude::*, px, uniform_list,
};
use std::{collections::HashMap, ops::Range};

/// A mix as it was written, and when everything in it happens.
pub(crate) struct Page {
    text: Vec<SharedString>,
    /// For each row that waits for a moment, which lines do, as it may be repeated.
    moments: HashMap<usize, Vec<usize>>,
    /// How many seconds into the mix each line is performed, once that is known.
    pub(crate) times: Vec<f64>,
    /// Finds `times`.
    pub(crate) timing: Option<Task<()>>,
    scroll: UniformListScrollHandle,
    /// The row that was happening when last drawn.
    row_drawn: Option<usize>,
    /// That row is out of sight, so the text stays where it is.
    is_elsewhere: bool,
}

impl Page {
    pub(crate) fn new(text: Vec<String>, lines: &[Line]) -> Self {
        let mut moments = HashMap::<_, Vec<_>>::new();
        for (index, line) in lines.iter().enumerate() {
            if line.is_moment {
                moments.entry(line.row).or_default().push(index);
            }
        }
        Self {
            text: text.into_iter().map(SharedString::from).collect(),
            moments,
            times: Vec::new(),
            timing: None,
            scroll: UniformListScrollHandle::new(),
            row_drawn: None,
            is_elsewhere: false,
        }
    }

    /// Keeps the row that is happening in sight, unless someone is looking at another.
    pub(crate) fn follow(&self, row: usize) {
        if !self.is_elsewhere {
            self.scroll.scroll_to_item(row, ScrollStrategy::Center);
        }
    }
}

impl Performance {
    /// How long until the line to look out for, when the last moment was so many seconds ago.
    fn remaining(&self, waited: f64) -> Option<f64> {
        let times = &self.page.as_ref()?.times;
        let next = times.get(self.marked())?;
        let done = &self.lines[..self.performed];
        let last = done.iter().rposition(Line::waits);
        let last = last.map_or(0.0, |last| times[last]);
        Some(next - last - waited)
    }

    /// When the moment comes that a row waits for, or, beside the marked row, how long is left.
    fn time_beside(&self, row: usize, waited: f64) -> Option<SharedString> {
        let clock = |seconds: f64| {
            let seconds = seconds.max(0.0) as u64;
            format!("{}:{:02}", seconds / 60, seconds % 60)
        };
        if self.is_ready && !self.is_going() && self.row_now() == Some(row) {
            return Some(format!("-{}", clock(self.remaining(waited)?)).into());
        }
        let page = self.page.as_ref()?;
        let moments = page.moments.get(&row)?;
        let next = moments.iter().find(|index| **index >= self.performed);
        let time = page.times.get(*next.or(moments.last())?)?;
        Some(clock(*time).into())
    }
}

impl DjView {
    fn page(&self) -> Option<&Page> {
        self.performance.as_ref()?.page.as_ref()
    }

    pub(crate) fn is_showing_mix(&self) -> bool {
        self.page().is_some()
    }

    pub(crate) fn time_beside(&self, row: usize) -> Option<SharedString> {
        let performance = self.performance.as_ref()?;
        performance.time_beside(row, self.snapshot.waited)
    }

    /// Notices whether someone has scrolled away from the line that is happening, to look at another.
    /// To be called before drawing, while it is known where everything was last drawn.
    pub(crate) fn notice_scrolling(&mut self) {
        let performance = self.performance.as_mut();
        let Some(page) = performance.and_then(|performance| performance.page.as_mut()) else {
            return;
        };
        let bounds = self.bounds.borrow();
        let is_drawn = bounds.keys().any(|on| matches!(on, Control::Line(_)));
        let row = page.row_drawn;
        page.is_elsewhere =
            is_drawn && row.is_some_and(|row| !bounds.contains_key(&Control::Line(row + 1)));
    }

    pub(crate) fn mix_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = self.performance.as_mut().and_then(|performance| {
            let row = performance.row_now();
            let page = performance.page.as_mut()?;
            page.row_drawn = row;
            let rows = cx.processor(|view, rows: Range<usize>, _, cx| {
                rows.map(|row| view.mix_row(row, cx)).collect::<Vec<_>>()
            });
            let list = uniform_list("mix", page.text.len(), rows).size_full();
            Some(list.track_scroll(&page.scroll))
        });
        let is_open = self.panels().library_open;
        panel()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.browser_heading(cx))
            .when(is_open, |panel| {
                panel.child(div().flex_1().min_h_0().children(list))
            })
    }

    fn mix_row(&self, row: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = self.page().and_then(|page| page.text.get(row));
        let text = text.cloned().unwrap_or_default();
        let is_now = self.line_now() == Some(row + 1);
        let title =
            section(without_comment(&text)).map(|title| SharedString::from(title.to_owned()));
        let is_title = title.is_some();
        let is_note = text.trim_start().starts_with('#');
        let color = match (is_now || is_title, is_note) {
            (true, _) => theme::text(),
            (false, true) => theme::text().opacity(0.75),
            (false, false) => theme::muted(),
        };
        let control = Control::Line(row + 1);
        self.area(control, cx)
            .h(px(20.0))
            .px_3()
            .rounded_sm()
            .text_size(px(12.0))
            .text_color(color)
            .when(!is_note && !is_title, |line| {
                line.font_family(theme::NUMBER_FONT)
            })
            .when(is_title, |line| line.font_weight(FontWeight::SEMIBOLD))
            .cursor_pointer()
            .hover(|style| style.bg(theme::raised()))
            .when(is_now, |line| line.bg(theme::hovered()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| view.press(control, cx)),
            )
            .flex()
            .gap_4()
            .child(
                number(self.time_beside(row).unwrap_or_default())
                    .w(px(36.0))
                    .text_right(),
            )
            .child(title.unwrap_or(text))
    }
}
