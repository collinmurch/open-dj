use crate::{
    Control, DeckControl, DjView,
    keys::{self, KeyAction},
    theme,
    widgets::{Face, HANDLE, key_hint, panel},
};
use engine::{Band, DeckId};
use gpui::{Context, Div, Stateful, div, prelude::*, px, relative};

impl DjView {
    pub(crate) fn mixer_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let channels = DeckId::ALL.map(|id| self.channel(id, cx));
        let [monitor_a, monitor_b] = DeckId::ALL.map(|id| self.monitor_button(id, cx));
        let crossfader = self.slider(Control::Crossfader, "CROSSFADER", theme::muted(), cx);
        let hint = |position| {
            let key = keys::key_that(self.chord, |action| {
                action == KeyAction::Crossfade(position)
            });
            let hint = key.map(|key| key_hint(key, theme::muted()));
            div().absolute().bottom(px(4.0)).children(hint)
        };
        panel()
            .flex_none()
            .w(px(self.panels().mixer))
            .flex()
            .flex_col()
            .gap_3()
            .child(div().flex_1().min_h_0().flex().gap_6().children(channels))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(monitor_a)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            // Level with the middle of the buttons.
                            .pt(px(5.0))
                            .child(crossfader)
                            .child(hint(0.0).left(px(4.0)))
                            .child(hint(1.0).right(px(4.0))),
                    )
                    .child(monitor_b),
            )
    }

    fn channel(&self, id: DeckId, cx: &mut Context<Self>) -> Div {
        let deck = self.snapshot.deck(id);
        let accent = theme::accent(id);
        let at = |control| Control::Deck(id, control);
        let sliders = [
            (DeckControl::Trim, "TRIM"),
            (DeckControl::Eq(Band::High), "HIGH"),
            (DeckControl::Eq(Band::Mid), "MID"),
            (DeckControl::Eq(Band::Low), "LOW"),
            (DeckControl::Filter, "FILT"),
            (DeckControl::Echo, "ECHO"),
            (DeckControl::Fader, "LEVEL"),
        ]
        .map(|(control, label)| {
            self.slider(at(control), label, accent, cx)
                .flex_1()
                .min_w_0()
        });
        let too_loud = deck.peak > 1.0;
        let level = div()
            .w_full()
            .h(relative(deck.peak.min(1.0)))
            .rounded_sm()
            .bg(if too_loud { theme::warning() } else { accent });
        // As tall as the level slider beside it, which shows how loud is full.
        let meter = div()
            .h_full()
            .w(px(6.0))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div().flex_1().py(px(HANDLE / 2.0)).child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .justify_end()
                        .child(level),
                ),
            )
            .child(div().text_size(px(10.0)).invisible().child("0"));
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .gap(px(2.0))
            .children(sliders)
            .child(meter)
    }

    fn monitor_button(&self, id: DeckId, cx: &mut Context<Self>) -> Stateful<Div> {
        let control = Control::Deck(id, DeckControl::Monitor);
        let deck = self.snapshot.deck(id);
        self.button(control, Face::Icon("headphones"), theme::accent(id), cx)
            .flex_none()
            .w(px(40.0))
            // Lit but dim: it will be heard once there are headphones.
            .when(deck.monitor && !self.outputs.has_headphones(), |button| {
                button.opacity(0.4)
            })
    }
}
