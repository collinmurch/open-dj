use crate::{
    Control, DeckControl, DjView, theme,
    widgets::{Face, panel},
};
use engine::{Band, DeckId};
use gpui::{Context, Div, div, prelude::*, px, relative};

impl DjView {
    pub(crate) fn mixer_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let channels = DeckId::ALL.map(|id| self.channel(id, cx));
        let crossfader = self.slider(Control::Crossfader, "CROSSFADER", theme::muted(), cx);
        panel()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().flex_1().min_h_0().flex().gap_6().children(channels))
            .child(crossfader)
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
            (DeckControl::Fader, "LEVEL"),
        ]
        .map(|(control, label)| self.slider(at(control), label, accent, cx));
        let too_loud = deck.peak > 1.0;
        let level = div()
            .w_full()
            .h(relative(deck.peak.min(1.0)))
            .rounded_sm()
            .bg(if too_loud { theme::warning() } else { accent });
        let meter = div()
            .w(px(6.0))
            .h_full()
            .flex()
            .flex_col()
            .justify_end()
            .rounded_sm()
            .bg(theme::raised())
            .child(level);
        let monitor = self.button(
            at(DeckControl::Monitor),
            Face::Icon("headphones"),
            accent,
            cx,
        );
        // Lit but dim: it will be heard once there are headphones.
        let monitor = monitor.when(deck.monitor && !self.outputs.has_headphones(), |button| {
            button.opacity(0.4)
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .gap(px(2.0))
                    .children(sliders)
                    .child(meter),
            )
            .child(div().flex().child(monitor))
    }
}
