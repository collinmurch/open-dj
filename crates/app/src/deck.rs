use crate::{
    Control, DeckControl, DjView,
    browser::Carried,
    keys, theme, waveform,
    widgets::{Face, clock, key_hint, number},
};
use engine::{CueAction, DeckId};
use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString, Stateful,
    div, prelude::*, px,
};

const ENDING_SECONDS: f64 = 30.0;

impl DjView {
    /// Lets a library row be dropped on `area` to load it.
    fn accepts_tracks(
        &self,
        id: DeckId,
        area: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        area.when(cx.has_active_drag(), |area| {
            area.border_color(theme::accent(id).opacity(0.35))
        })
        .drag_over::<Carried>(move |style, _, _, _| style.border_color(theme::accent(id)))
        .on_drop(cx.listener(move |view, carried: &Carried, _, cx| {
            view.load(id, carried.0.clone(), cx);
        }))
    }

    pub(crate) fn waveform_strip(
        &self,
        id: DeckId,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let control = Control::Deck(id, DeckControl::Waveform);
        let deck = *self.snapshot.deck(id);
        let strip = self
            .area(control, cx)
            .h(px(self.panels().strip))
            .w_full()
            .overflow_hidden()
            .border_1()
            .border_color(theme::panel())
            .bg(theme::panel())
            .when(deck.track.is_some(), |strip| {
                strip.cursor_grab().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, event: &MouseDownEvent, _, _| {
                        view.grip_waveform(id, event.position);
                    }),
                )
            })
            .child(waveform::scrolling(id, deck, self.loaded(id)))
            .children(keys::key_for(control, self.chord).map(|key| {
                key_hint(key, theme::muted())
                    .absolute()
                    .top(px(4.0))
                    .right(px(4.0))
                    .px(px(4.0))
                    .py(px(2.0))
                    .rounded_sm()
                    .bg(theme::panel().opacity(0.85))
            }));
        self.accepts_tracks(id, strip, cx)
    }

    pub(crate) fn deck_panel(
        &self,
        id: DeckId,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let deck = *self.snapshot.deck(id);
        let at = |control| Control::Deck(id, control);
        let accent = theme::accent(id);
        let named = deck.track.is_some() && !self.is_loading_deck(id);
        let heading = div()
            .flex()
            .items_center()
            .gap_3()
            .h(px(32.0))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(!named, |title| title.text_color(theme::muted()))
                    .children(self.label(at(DeckControl::Panel))),
            )
            .children(deck.bpm.map(|bpm| {
                number(format!("{bpm:.2}"))
                    .text_size(px(26.0))
                    .text_color(accent)
            }));

        let pointed = self.pointed_time(id);
        let remaining = deck.duration - deck.position;
        let ending = deck.playing && remaining < ENDING_SECONDS;
        let times = div()
            .flex()
            .justify_between()
            .text_color(theme::muted())
            .when(deck.track.is_none(), |times| times.invisible())
            .child(match pointed {
                Some(time) => number(format!("→ {}", clock(time))).text_color(theme::text()),
                None => number(clock(deck.position)),
            })
            .child(
                number(format!("-{}", clock(remaining)))
                    .when(ending, |time| time.text_color(theme::warning())),
            );

        let overview = self
            .slider_area(at(DeckControl::Overview), cx)
            .flex_1()
            .overflow_hidden()
            .rounded_md()
            .bg(theme::background())
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                let overview = Control::Deck(id, DeckControl::Overview);
                view.point_at(overview, event.position, cx);
            }))
            .child(waveform::overview(id, deck, self.loaded(id), pointed));

        let mut button = |control, face| {
            let needs_track = matches!(control, DeckControl::Cue | DeckControl::Play);
            self.button(at(control), face, accent, cx)
                .when(needs_track && deck.track.is_none(), |button| {
                    button.opacity(0.4)
                })
        };
        let play = if at(DeckControl::Play).is_on(&self.snapshot) == Some(true) {
            "pause"
        } else {
            "play"
        };
        let buttons = div().flex().gap_1().children([
            button(
                DeckControl::Cue,
                Face::Text(cue_label(deck.cue_action).into()),
            ),
            button(DeckControl::Play, Face::Icon(play)),
            button(DeckControl::Sync, Face::Text("SYNC".into())),
            button(
                DeckControl::Loop,
                Face::Text(loop_label(deck.looping.map(|looping| looping.beats))),
            ),
        ]);

        let body = self
            .place(at(DeckControl::Panel))
            .flex_1()
            .min_w_0()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(match self.is_shown_by_mix(at(DeckControl::Panel)) {
                true => accent,
                false => theme::panel(),
            })
            .bg(theme::panel())
            .flex()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(heading)
                    .child(overview)
                    .child(times)
                    .child(buttons),
            )
            .child(
                div()
                    .flex()
                    .child(self.slider(at(DeckControl::Key), "KEY", accent, cx))
                    .child(self.slider(at(DeckControl::Tempo), "TEMPO", accent, cx)),
            );
        self.accepts_tracks(id, body, cx)
    }
}

/// What repeats, in beats.
pub fn loop_label(beats: Option<f64>) -> SharedString {
    match beats {
        None => "LOOP".into(),
        Some(beats) if beats < 1.0 && (1.0 / beats).fract() == 0.0 => {
            format!("1/{:.0}", 1.0 / beats).into()
        }
        Some(beats) => format!("{beats}").into(),
    }
}

/// Says so when pressing would move the cue point, rather than go to it.
pub fn cue_label(action: CueAction) -> &'static str {
    match action {
        CueAction::Set => "SET CUE",
        CueAction::Return | CueAction::Listen => "CUE",
    }
}
