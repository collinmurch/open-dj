//! The top of the window: what is open, what went wrong, and where sound goes.

use crate::{
    Bus, Control, DjView,
    layout::{BAR, Pane},
    theme,
    widgets::{Face, icon},
};
use gpui::{Context, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px};

/// The system's own buttons are drawn here, except in full screen.
const SYSTEM_BUTTONS: f32 = 80.0;
const LONGEST_TITLE: f32 = 320.0;

impl DjView {
    /// The mix being performed, or else the folder that is open.
    pub fn title(&self) -> SharedString {
        if let Some(page) = self.page() {
            return page.name.clone();
        }
        self.music.folder_name()
    }

    pub(crate) fn title_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // Without its rows, a list still shows which of them is selected.
        let is_open = self.arrangement.is_open(Pane::Library);
        let selected = self.selected_name().filter(|_| !is_open);
        let (words, color) = match (self.problem(), selected) {
            (None, Some(name)) => (name, theme::text()),
            (None, None) => (self.message(), theme::muted()),
            (Some(problem), _) => (problem, theme::warning()),
        };
        let is_mix = self.page().is_some();
        let ink = if is_mix {
            theme::text()
        } else {
            theme::muted()
        };
        let eject = is_mix.then(|| {
            self.plain_button(Control::EjectMix, Face::Icon("eject"), cx)
                .on_click(cx.listener(|view, _, _, cx| view.eject_mix(cx)))
        });
        let inset = if window.is_fullscreen() {
            theme::INSET
        } else {
            SYSTEM_BUTTONS
        };
        div()
            .id("title_bar")
            .flex_none()
            .h(px(BAR))
            .pl(px(inset))
            .pr(px(theme::INSET))
            .flex()
            .items_center()
            .gap_2()
            .bg(theme::bar())
            .border_b(px(theme::HAIRLINE))
            .border_color(theme::hairline())
            .child(
                div()
                    .max_w(px(LONGEST_TITLE))
                    .pl_1()
                    .truncate()
                    .text_color(ink)
                    .child(self.title()),
            )
            .child(self.play_or_pause_button(cx))
            .children(eject)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .truncate()
                    .text_center()
                    .text_color(color)
                    .child(words),
            )
            .child(self.output_menu(Bus::Main, "speaker", cx))
            .child(self.output_menu(Bus::Headphones, "headphones", cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, window, _| {
                    if event.click_count == 2 {
                        window.titlebar_double_click();
                    } else {
                        view.pointer.hold_window(true);
                    }
                }),
            )
            // Only once it moves, as the system takes over from there and a click would be lost.
            .on_mouse_move(cx.listener(|view, _, window, _| {
                if view.pointer.hold_window(false) {
                    window.start_window_move();
                }
            }))
    }

    fn output_menu(
        &self,
        bus: Bus,
        name: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let control = Control::Output(bus);
        let is_open = self.popup.of() == Some(control);
        let button = self
            .plain_button(control, Face::Both(name, self.outputs.current(bus)), cx)
            .child(icon("chevron", 10.0, theme::muted()))
            .aria_expanded(is_open)
            .when(is_open, |button| button.bg(theme::hovered()))
            .on_click(cx.listener(move |view, _, _, cx| view.toggle_menu_under(control, cx)));
        let corner = div().absolute().bottom_0().right_0();
        div()
            .relative()
            .child(button)
            .child(corner.children(self.popup_under(control, cx)))
    }
}
