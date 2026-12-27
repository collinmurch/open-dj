//! The music there is to play.

use crate::{
    Control, DeckControl, DjView,
    dragging::Carried,
    keys, theme,
    widgets::{clock, number},
};
use engine::DeckId;
use gpui::{AnyElement, ClickEvent, Context, div, prelude::*, px};

impl DjView {
    pub(crate) fn browser_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let why = "Open or drop a folder of music to begin";
        self.list_panel("library", &self.music.list, why, Self::track_row, cx)
    }

    fn track_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let entry = &self.music.list.items[index];
        let (bpm, length) = match entry.summary {
            Some(summary) => (
                summary.bpm.map_or("–".into(), |bpm| format!("{bpm:.1}")),
                clock(summary.seconds),
            ),
            None if self.music.unread() > 0 => ("…".into(), "…".into()),
            None => ("–".into(), "–".into()),
        };
        let control = Control::Row(index);
        let is_selected = self.music.list.is_selected(index);
        let is_in_hand = self.is_row_in_hand(control, is_selected);
        let decks = DeckId::ALL.map(|id| {
            let is_on = self.snapshot.deck(id).track == Some(entry.id);
            let accent = theme::accent(id);
            if is_in_hand {
                // Lit if the track is on the deck already.
                let load = Control::Deck(id, DeckControl::Load);
                let key = keys::key_for(load, self.hands.chord).filter(|_| is_selected);
                let button = self.row_button(control, load, is_on, accent, key, cx);
                return Some(button.into_any_element());
            }
            let dot = || div().size(px(8.0)).rounded_full().bg(accent);
            is_on.then(|| dot().into_any_element())
        });
        self.item_row(control, entry, is_selected, cx)
            .children(decks.into_iter().flatten())
            .child(number(bpm).w(px(60.0)).text_right())
            .child(
                number(length)
                    .w(px(70.0))
                    .text_right()
                    .text_color(theme::muted()),
            )
            .on_click(cx.listener(|view, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    view.load_on_free_deck(cx);
                }
            }))
            .on_drag(Carried::Track(entry.clone()), |carried, _, _, cx| {
                cx.new(|_| carried.clone())
            })
            .into_any_element()
    }
}
