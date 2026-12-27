//! The text of a mix, following along as it is performed.

use crate::{
    Control, DjView,
    motion::Glow,
    page::{Kind, Page, ROW},
    performance::Performance,
    scroll::MARGIN,
    theme,
    widgets::{Face, number},
};
use gpui::{
    Context, FontWeight, MouseButton, MouseDownEvent, Pixels, SharedString, StyledText, div,
    prelude::*, px, uniform_list,
};
use std::ops::Range;

/// As wide as the times get.
const TIME: Pixels = px(40.0);

impl DjView {
    pub(crate) fn page(&self) -> Option<&Page> {
        self.performance.as_ref()?.page.as_ref()
    }

    pub(crate) fn page_mut(&mut self) -> Option<&mut Page> {
        self.performance.as_mut()?.page.as_mut()
    }

    /// Whether the text of the mix is somewhere else than the mix.
    pub(crate) fn is_looking_elsewhere(&self) -> bool {
        self.page().is_some_and(|page| page.is_elsewhere)
    }

    pub(crate) fn look_back(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.page_mut() {
            page.is_elsewhere = false;
        }
        cx.notify();
    }

    pub(crate) fn time_beside(&self, row: usize) -> Option<SharedString> {
        let performance = self.performance.as_ref()?;
        performance.time_beside(row, &self.snapshot)
    }

    /// Returns whether the text of the mix has moved.
    pub(crate) fn follow_mix(&mut self, height: f32) -> bool {
        let Some(performance) = &mut self.performance else {
            return false;
        };
        let row = performance.row_now();
        let page = performance.page.as_mut();
        page.is_some_and(|page| page.follow(row, height, &self.motion))
    }

    pub(crate) fn mix_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = self.page().map(|page| {
            let rows = cx.processor(|view, rows: Range<usize>, _, cx| {
                rows.map(|row| view.mix_row(row, cx)).collect::<Vec<_>>()
            });
            uniform_list("mix", page.rows.len(), rows)
                .track_scroll(&page.scroll.handle)
                .py(px(MARGIN))
                .size_full()
        });
        let now = self.performance.as_ref().and_then(Performance::row_now);
        let now = self.page().zip(now);
        let is_above = now.is_some_and(|(page, row)| page.scroll.is_above(row));
        let arrow = if is_above { "up" } else { "down" };
        let mut floating = |control: Control, icon| {
            let face = Face::Both(icon, control.title().into());
            self.plain_button(control, face, cx)
                .border_1()
                .border_color(theme::handle())
        };
        let reset = self
            .has_strayed()
            .then(|| floating(Control::ResetMix, "back"));
        let follow = self
            .is_looking_elsewhere()
            .then(|| floating(Control::Follow, arrow));
        let reset = reset
            .map(|button| button.on_click(cx.listener(|view, _, _, cx| view.reset_to_mix(cx))));
        let follow =
            follow.map(|button| button.on_click(cx.listener(|view, _, _, cx| view.look_back(cx))));
        let (above, below) = if is_above {
            (follow, None)
        } else {
            (None, follow)
        };
        let side = || div().absolute().w_full().flex().justify_center().gap_2();
        div()
            .relative()
            .size_full()
            .children(list)
            .child(side().top(px(theme::INSET)).children(above))
            .child(
                side()
                    .bottom(px(theme::INSET))
                    .children(reset)
                    .children(below),
            )
    }

    fn mix_row(&self, row: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let control = Control::Line(row + 1);
        let is_now = self.line_now() == Some(row + 1);
        let performance = self.performance.as_ref();
        let round = performance.and_then(|performance| performance.round_beside(row));
        let page = self.page();
        let is_done = performance
            .zip(page)
            .is_none_or(|(performance, page)| page.outline.is_done(row, performance.marked()));
        let is_cancelled = performance.is_some_and(|performance| performance.is_row_cancelled(row));
        let written = page.and_then(|page| page.rows.get(row)).map(|row| {
            let highlights = match is_cancelled {
                true => vec![(row.code.clone(), theme::cancelled())],
                false => row.highlights.clone(),
            };
            let text = StyledText::new(row.text.clone()).with_highlights(highlights);
            div()
                .flex_1()
                .truncate()
                .map(|written| match row.kind {
                    Kind::Title => written.font_weight(FontWeight::SEMIBOLD),
                    Kind::Note => written.text_color(theme::muted()),
                    Kind::Code => written.font_family(theme::CODE_FONT).text_size(theme::CODE),
                })
                .child(text)
        });
        // It was the last to happen, and fades as the next one lights.
        let glow = self.motion.glow(control, Glow::Performed, is_now);
        let time = number(self.time_beside(row).unwrap_or_default())
            .flex_none()
            .w(TIME)
            .text_right()
            .text_size(theme::LABEL)
            .map(|time| match is_now {
                true => time.font_weight(FontWeight::SEMIBOLD),
                false => time.text_color(theme::faint()),
            });
        self.list_row(control, ROW, is_now, cx)
            .pl_0()
            .when(!is_now && glow > 0.0, |line| {
                line.bg(theme::pane().blend(theme::selected().opacity(glow)))
            })
            .child(
                div()
                    .w(px(3.0))
                    .h_full()
                    .mr(px(theme::INSET - 3.0))
                    .when(is_now, |bar| bar.bg(theme::text())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(is_done && !is_now, |line| line.opacity(0.45))
                    .child(time)
                    .children(written)
                    .children(round.map(|round| {
                        number(round)
                            .pr(px(theme::INSET))
                            .text_size(theme::LABEL)
                            .text_color(theme::muted())
                    })),
            )
            .on_mouse_down(
                MouseButton::Left,
                // The text may have moved since the first of two clicks, and the second is still about
                // that line.
                cx.listener(
                    move |view, event: &MouseDownEvent, _, cx| match event.click_count {
                        2 => view.play_from_there(cx),
                        _ => view.press(control, cx),
                    },
                ),
            )
    }
}
