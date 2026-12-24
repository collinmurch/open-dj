use crate::{
    Control, DeckControl, DjView,
    keys::{self, KeyAction},
    layout::LEAST_MIXER,
    motion::Glow,
    theme,
    widgets::{Face, HANDLE, key_hint},
};
use engine::{Band, DeckId};
use gpui::{Context, Div, Stateful, div, prelude::*, px, relative};

/// What will be heard once there are headphones.
const FAINT: f32 = 0.4;

impl DjView {
    pub(crate) fn mixer_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let [channel_a, channel_b] = DeckId::ALL.map(|id| self.channel(id, cx));
        // Between the decks, as it belongs to neither.
        let headphone_mix = self
            .slider(Control::HeadphoneMix, "Phones", theme::muted(), cx)
            .flex_none()
            .when(!self.outputs.has_headphones(), |mix| mix.opacity(FAINT));
        let [monitor_a, monitor_b] = DeckId::ALL.map(|id| self.monitor_button(id, cx));
        let crossfader = self.slider(Control::Crossfader, "Crossfader", theme::muted(), cx);
        let hint = |position| {
            let key = keys::key_that(self.chord, |action| {
                action == KeyAction::Crossfade(position)
            });
            let hint = key.map(|key| key_hint(key, theme::muted()));
            div().absolute().bottom(px(4.0)).children(hint)
        };
        div()
            .flex_none()
            // While it opens or closes it is uncovered, not squeezed.
            .w(px(self.shown.mixer.max(LEAST_MIXER)))
            .h_full()
            .p(px(theme::INSET))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap_3()
                    .child(channel_a)
                    .child(headphone_mix)
                    .child(channel_b),
            )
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
            (DeckControl::Trim, "Trim"),
            (DeckControl::Eq(Band::High), "High"),
            (DeckControl::Eq(Band::Mid), "Mid"),
            (DeckControl::Eq(Band::Low), "Low"),
            (DeckControl::Filter, "Filter"),
            (DeckControl::Echo, "Echo"),
            (DeckControl::Fader, "Fader"),
        ]
        .map(|(control, label)| {
            self.slider(at(control), label, accent, cx)
                .flex_1()
                .min_w_0()
        });
        let clip = Glow::Clipped;
        let clip = self
            .motion
            .glow(at(DeckControl::Fader), clip, deck.peak > 1.0);
        let level = div()
            .absolute()
            .bottom_0()
            .w_full()
            .h(relative(deck.peak.min(1.0)))
            .bg(accent);
        let mark = div()
            .absolute()
            .bottom(relative(self.marks[id as usize].min(1.0)))
            .w_full()
            .h(px(2.0))
            .bg(theme::text());
        let clip = div()
            .absolute()
            .top(px(-6.0))
            .w_full()
            .h(px(4.0))
            .bg(theme::well().blend(theme::warning().opacity(clip)));
        // As tall as the level slider beside it, which shows how loud is full.
        let meter = div()
            .h_full()
            .w(px(6.0))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div().flex_1().py(px(HANDLE / 2.0)).child(
                    div()
                        .relative()
                        .size_full()
                        .bg(theme::well())
                        .child(level)
                        .when(self.marks[id as usize] > 0.01, |meter| meter.child(mark))
                        .child(clip),
                ),
            )
            .child(div().h(px(14.0)));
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
            .when(deck.monitor && !self.outputs.has_headphones(), |button| {
                button.opacity(FAINT)
            })
    }
}
