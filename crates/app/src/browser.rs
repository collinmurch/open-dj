use crate::{
    Control, DeckControl, DjView,
    keys::{self, KeyAction},
    scroll::MARGIN,
    theme,
    widgets::{clock, floating, key_hint, number},
};
use engine::DeckId;
use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, MouseButton, Pixels, Role, Window, div,
    prelude::*, px, uniform_list,
};
use library::Entry;
use std::ops::Range;

/// A library row in the user's hand, on its way to a deck.
#[derive(Clone, Debug)]
pub struct Carried(pub Entry);

impl Render for Carried {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        floating()
            .max_w(px(320.0))
            .px_3()
            .py_1()
            .text_color(theme::text())
            .text_size(theme::BODY)
            .font_family(theme::TEXT_FONT)
            .child(div().truncate().child(self.0.title.clone()))
    }
}

/// The height of a track in the library.
pub const ROW: Pixels = px(30.0);

impl DjView {
    pub(crate) fn browser_panel(
        &self,
        has_moved: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let list = uniform_list(
            "library",
            self.entries.len(),
            cx.processor(|view, rows: Range<usize>, _, cx| {
                rows.map(|index| view.row(index, cx)).collect()
            }),
        )
        .track_scroll(&self.scroll.handle)
        .py(px(MARGIN))
        .size_full();
        let empty = || {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::muted())
                .child("Open or drop a folder of music to begin")
        };
        div()
            .relative()
            .size_full()
            .map(|body| match self.entries.is_empty() {
                true => body.child(empty()),
                false => body.child(list),
            })
            .children(self.scrollbar(has_moved, None, cx))
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let entry = &self.entries[index];
        let (bpm, length) = match entry.summary {
            Some(summary) => (
                summary.bpm.map_or("–".into(), |bpm| format!("{bpm:.1}")),
                clock(summary.seconds),
            ),
            None if self.unread > 0 => ("…".into(), "…".into()),
            None => ("–".into(), "–".into()),
        };
        let on = |id| self.snapshot.deck(id).track == Some(entry.id);
        let decks = if index == self.pointed_row.unwrap_or(self.selected) {
            DeckId::ALL
                .map(|id| self.load_button(id, index, on(id), cx).into_any_element())
                .into()
        } else {
            let dot = |id| div().size(px(8.0)).rounded_full().bg(theme::accent(id));
            let decks = DeckId::ALL.into_iter().filter(|&id| on(id));
            decks
                .map(|id| dot(id).into_any_element())
                .collect::<Vec<_>>()
        };
        let selected = index == self.selected;
        // The key is on the part it moves.
        let browse = keys::key_that(self.chord, |action| action == KeyAction::Browse)
            .filter(|_| selected)
            .map(|key| key_hint(key, theme::muted()));
        self.list_row(Control::Row(index), ROW, selected, cx)
            .aria_label(entry.title.clone())
            .gap_3()
            // Clear of the scrollbar.
            .pr(px(2.0 * theme::INSET))
            .child(div().flex_1().truncate().child(entry.title.clone()))
            .children(browse)
            .children(decks)
            .child(number(bpm).w(px(60.0)).text_right())
            .child(
                number(length)
                    .w(px(70.0))
                    .text_right()
                    .text_color(theme::muted()),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| view.press(Control::Row(index), cx)),
            )
            .on_click(cx.listener(|view, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    view.load_on_free_deck(cx);
                }
            }))
            .on_drag(Carried(entry.clone()), |carried, _, _, cx| {
                cx.new(|_| carried.clone())
            })
            .into_any_element()
    }

    /// Lit if the track in that row is on the deck already.
    fn load_button(
        &self,
        id: DeckId,
        index: usize,
        lit: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let control = Control::Deck(id, DeckControl::Load);
        let accent = theme::accent(id);
        let faint = theme::selected().blend(accent.opacity(0.2));
        let background = self.shade(control, if lit { accent } else { faint }, accent);
        let ink = if lit { theme::ink() } else { accent };
        let ink = self.shade(control, ink, theme::ink());
        let key = keys::key_for(control, self.chord).filter(|_| index == self.selected);
        let name = ["Load A", "Load B"][id as usize];
        self.worked(control, Role::Button, cx)
            .h(px(20.0))
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .rounded(theme::SLIGHTLY_ROUND)
            .text_size(theme::LABEL)
            .font_weight(FontWeight::SEMIBOLD)
            .bg(background)
            .text_color(ink)
            .child(name)
            .children(key.map(|key| key_hint(key, ink)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    // Not also a press on the row, which a second one would load elsewhere.
                    cx.stop_propagation();
                    view.press(Control::Row(index), cx);
                    view.press(control, cx);
                }),
            )
    }
}
