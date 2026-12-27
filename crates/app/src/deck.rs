use crate::{
    Control, DeckControl, DjView, keys,
    layout::Pane,
    motion::{Glide, Motion, Peak},
    theme, waveform,
    widgets::{Face, clock, key_hint, number},
};
use engine::{CueAction, DeckId, DeckSnapshot, TrackId};
use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString, div,
    prelude::*, px,
};

const ENDING_SECONDS: f64 = 30.0;

/// What of a deck's looks depends on how it looked before.
pub(crate) struct Look {
    track: Option<TrackId>,
    /// How far the waveform of that track has come into sight.
    clear: Glide,
    peak: Peak,
    mark: f32,
}

impl Look {
    pub(crate) fn new(motion: &Motion) -> Self {
        Self {
            track: None,
            clear: Glide::at(1.0),
            peak: Peak::new(motion),
            mark: 0.0,
        }
    }

    /// To be called before drawing.
    pub(crate) fn begin(&mut self, deck: &DeckSnapshot, motion: &Motion) {
        self.mark = self.peak.hear(deck.peak, motion);
        if self.track != deck.track {
            self.track = deck.track;
            self.clear = Glide::at(0.0);
            self.clear.go(1.0, motion);
        }
    }

    /// The loudest it has been lately.
    pub(crate) fn mark(&self) -> f32 {
        self.mark
    }
}

impl DjView {
    /// Both moving waveforms, one over the other.
    pub(crate) fn waveforms(&self, cx: &mut Context<Self>) -> Div {
        let [a, b] = DeckId::ALL.map(|id| self.waveform_strip(id, cx));
        let line = div()
            .flex_none()
            .h(px(theme::HAIRLINE))
            .bg(theme::hairline());
        div().child(a).child(line).child(b)
    }

    fn waveform_strip(&self, id: DeckId, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let control = Control::Deck(id, DeckControl::Waveform);
        let deck = *self.snapshot.deck(id);
        self.area(control, cx)
            .h(px(self.arrangement.size(Pane::Waveforms)))
            .w_full()
            .overflow_hidden()
            .bg(theme::well())
            .when(deck.track.is_some(), |strip| {
                strip.cursor_grab().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, event: &MouseDownEvent, _, _| {
                        view.grip_waveform(id, event.position);
                    }),
                )
            })
            .child(waveform::scrolling(id, deck, self.drawn(id)))
            .children(self.waveform_veil(id))
            .children(keys::key_for(control, self.hands.chord).map(|key| {
                key_hint(key, theme::muted())
                    .absolute()
                    .top(px(4.0))
                    .right(px(4.0))
                    .px(px(4.0))
                    .py(px(2.0))
                    .rounded(theme::SLIGHTLY_ROUND)
                    .bg(theme::well().opacity(0.85))
            }))
            .children(self.deck_drop_target(id, cx))
    }

    /// Over the waveform of a track that has just been loaded, clearing.
    fn waveform_veil(&self, id: DeckId) -> Option<Div> {
        let clear = self.looks[id as usize].clear.place(&self.motion);
        let veil = || {
            div()
                .absolute()
                .inset_0()
                .bg(theme::well().opacity(1.0 - clear))
        };
        (clear < 1.0).then(veil)
    }

    /// The track, and how fast it goes.
    fn heading(&self, id: DeckId) -> Div {
        let deck = self.snapshot.deck(id);
        let named = deck.track.is_some() && !self.is_loading_deck(id);
        div()
            .flex()
            .items_center()
            .gap_3()
            .h(px(30.0))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(!named, |title| title.text_color(theme::muted()))
                    .children(self.label(Control::Deck(id, DeckControl::Panel))),
            )
            .children(deck.bpm.map(|bpm| {
                number(format!("{bpm:.2}"))
                    .text_size(theme::DISPLAY)
                    .text_color(theme::accent(id))
            }))
    }

    pub(crate) fn deck_panel(
        &self,
        id: DeckId,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let deck = *self.snapshot.deck(id);
        let at = |control| Control::Deck(id, control);
        let accent = theme::accent(id);
        let heading = self.heading(id);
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
            .rounded(theme::SLIGHTLY_ROUND)
            .bg(theme::well())
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                let overview = Control::Deck(id, DeckControl::Overview);
                view.point_at(overview, event.position, cx);
            }))
            .child(waveform::overview(id, deck, self.drawn(id), pointed))
            .children(self.waveform_veil(id));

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
            button(DeckControl::Sync, Face::Text("Sync".into())),
        ]);
        let buttons = buttons.child(self.loop_buttons(id, cx));

        self.place(at(DeckControl::Panel))
            .flex_1()
            .min_w_0()
            .p(px(theme::INSET))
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
                    .child(self.slider(at(DeckControl::Key), "Key", accent, cx))
                    .child(self.slider(at(DeckControl::Tempo), "Tempo", accent, cx)),
            )
            .children(self.mix_ring(at(DeckControl::Panel), px(0.0)))
            .children(self.deck_drop_target(id, cx))
    }

    /// Goes round as many beats as it says, with a button on either side for half as many and twice.
    fn loop_buttons(&self, id: DeckId, cx: &mut Context<Self>) -> Div {
        const STEP: f32 = 20.0;
        const WIDTH: f32 = 46.0;

        let accent = theme::accent(id);
        let beats = beats_label(self.loop_beats(id));
        let mut button = |control, face, width| {
            let button = self.button(Control::Deck(id, control), face, accent, cx);
            button.flex_none().w(px(width)).rounded_none()
        };
        let halve = button(DeckControl::LoopHalve, Face::Icon("less"), STEP);
        let toggle = button(DeckControl::Loop, Face::Both("loop", beats), WIDTH);
        let double = button(DeckControl::LoopDouble, Face::Icon("more"), STEP);
        div()
            .flex_none()
            .flex()
            .gap(px(theme::HAIRLINE))
            .child(halve.rounded_l(theme::ROUND))
            .child(toggle)
            .child(double.rounded_r(theme::ROUND))
    }
}

fn beats_label(beats: f64) -> SharedString {
    if beats < 1.0 && (1.0 / beats).fract() == 0.0 {
        format!("1/{:.0}", 1.0 / beats).into()
    } else {
        format!("{beats}").into()
    }
}

/// Says so when pressing would move the cue point, rather than go to it.
pub fn cue_label(action: CueAction) -> &'static str {
    match action {
        CueAction::Set => "Set Cue",
        CueAction::Return | CueAction::Listen => "Cue",
    }
}
