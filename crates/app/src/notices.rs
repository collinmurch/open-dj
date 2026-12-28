//! What is said over the text of a mix when it no longer goes as it was written, each with what to do
//! about it.

use crate::{
    Control, DjView,
    layout::Pane,
    performance::Performance,
    tabs::Tab,
    theme,
    widgets::{Face, floating},
};
use gpui::{Context, Div, Styled, div, prelude::*};

struct Notice {
    words: &'static str,
    /// What to press, if it is up to the user.
    answer: Option<Answer>,
}

struct Answer {
    control: Control,
    icon: &'static str,
    act: fn(&mut DjView, &mut Context<DjView>),
}

const TAKEN_IN: Notice = Notice {
    words: "Changes loaded",
    answer: None,
};
const FILE_CHANGED: Notice = Notice {
    words: "File has changed",
    answer: Some(Answer {
        control: Control::LoadChanges,
        icon: "reload",
        act: DjView::load_changes,
    }),
};
const BOARD_CHANGED: Notice = Notice {
    words: "Board has changed",
    answer: Some(Answer {
        control: Control::ResetMix,
        icon: "back",
        act: DjView::reset_to_mix,
    }),
};

impl DjView {
    /// Those that are in sight, over the text.
    fn notices(&self) -> impl Iterator<Item = Notice> + use<> {
        let is_shown = self.arrangement.is_open(Pane::Library) && self.tab() == Tab::Performance;
        let performance = self.performance.as_ref().filter(|_| is_shown);
        let is_there = |has: fn(&Performance) -> bool| performance.is_some_and(has);
        let notices = [
            is_there(Performance::has_taken_in).then_some(TAKEN_IN),
            is_there(Performance::has_offer).then_some(FILE_CHANGED),
            (is_shown && self.has_strayed()).then_some(BOARD_CHANGED),
        ];
        notices.into_iter().flatten()
    }

    /// Whether there is one with this to press.
    pub(crate) fn is_noticed(&self, answer: Control) -> bool {
        let mut answers = self.notices().filter_map(|notice| notice.answer);
        answers.any(|other| other.control == answer)
    }

    /// The words of all that are shown, or `None` without any.
    pub fn noticed(&self) -> Option<String> {
        let words = self.notices().map(|notice| notice.words);
        let words = words.collect::<Vec<_>>();
        (!words.is_empty()).then(|| words.join(", "))
    }

    pub(crate) fn notice_boxes(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let boxes = self.notices().map(|Notice { words, answer }| {
            let button = answer.map(|answer| self.answer_button(answer, cx));
            floating()
                .h(theme::NOTICE)
                .px_3()
                .when(button.is_some(), Styled::pr_1)
                .flex()
                .items_center()
                .gap_3()
                .child(div().text_color(theme::muted()).child(words))
                .children(button)
        });
        boxes.collect()
    }

    fn answer_button(&self, answer: Answer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Answer { control, icon, act } = answer;
        self.plain_button(control, Face::Both(icon, control.title().into()), cx)
            // Nearer than what it is on.
            .bg(self.shade(control, theme::hovered(), theme::handle()))
            .on_click(cx.listener(move |view, _, _, cx| act(view, cx)))
    }
}
