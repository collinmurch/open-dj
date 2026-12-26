//! The top of the window: what is open, what went wrong, and where sound goes.

use crate::{
    Bus, Control, DjView,
    layout::{BAR, Pane},
    motion::Glow,
    theme::{self, HAIRLINE},
    widgets::{Face, floating, icon},
};
use gpui::{
    Anchor, Context, Div, MouseButton, MouseDownEvent, Role, SharedString, Window, anchored,
    deferred, div, prelude::*, px,
};
use std::path::Path;

/// The system's own buttons are drawn here, except in full screen.
const SYSTEM_BUTTONS: f32 = 80.0;
const LONGEST_TITLE: f32 = 320.0;

impl DjView {
    /// The mix being performed, or else the folder that is open.
    pub fn title(&self) -> SharedString {
        if let Some(page) = self.page() {
            return page.name.clone();
        }
        let Some(folder) = &self.folder else {
            return "".into();
        };
        match folder.strip_prefix(&self.home) {
            Ok(inside) => Path::new("~").join(inside).display().to_string().into(),
            Err(_) => folder.display().to_string().into(),
        }
    }

    pub(crate) fn title_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // Without its rows, a list still shows which of them is selected.
        let is_open = self.layout.is_open(Pane::Library);
        let selected = self.selected_name().filter(|_| !is_open);
        let (words, color) = match (&self.status, selected) {
            (None, Some(name)) => (name, theme::text()),
            (None, None) => (self.message(), theme::muted()),
            (Some(problem), _) => (problem.clone(), theme::warning()),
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
            .border_b(px(HAIRLINE))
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
                        view.is_moving_window = true;
                    }
                }),
            )
            // Only once it moves, as the system takes over from there and a click would be lost.
            .on_mouse_move(cx.listener(|view, _, window, _| {
                if std::mem::take(&mut view.is_moving_window) {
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
        let is_open = self.menu == Some(bus);
        let glow = self.motion.glow(control, Glow::Open, is_open);
        let button = self
            .plain_button(control, Face::Both(name, self.outputs.current(bus)), cx)
            .child(icon("chevron", 10.0, theme::muted()))
            .aria_expanded(is_open)
            .when(is_open, |button| button.bg(theme::hovered()))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.menu = (view.menu != Some(bus)).then_some(bus);
                cx.notify();
            }));
        let menu = (glow > 0.0).then(|| {
            let menu = self.choices(bus, is_open, cx).opacity(glow);
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(8.0))
                    .child(menu),
            )
            .with_priority(1)
        });
        div()
            .relative()
            .child(button)
            .child(div().absolute().bottom_0().right_0().children(menu))
    }

    /// Where a bus can play. Once closed it cannot be used, though it can still be seen as it fades.
    fn choices(&self, bus: Bus, is_open: bool, cx: &mut Context<Self>) -> Div {
        let choices = self.outputs.choices(bus).into_iter().enumerate();
        let rows = choices.map(|(index, choice)| {
            let mark = match choice.is_chosen {
                true => icon("check", 12.0, theme::text()).into_any_element(),
                false => div().w(px(12.0)).into_any_element(),
            };
            let row = div()
                .h(theme::BUTTON)
                .px_2()
                .flex()
                .items_center()
                .gap_2()
                .rounded(theme::SLIGHTLY_ROUND)
                .child(mark)
                .child(div().truncate().child(choice.label));
            if !is_open {
                return row.into_any_element();
            }
            let control = Control::Choice(index);
            let outlet = choice.outlet;
            self.area(control, cx)
                .role(Role::MenuItem)
                .rounded(theme::SLIGHTLY_ROUND)
                // At once: in a menu, two rows never look chosen.
                .when(self.is_pointed(control), |area| area.bg(theme::handle()))
                .child(row)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.menu = None;
                    view.choose_output(bus, outlet.clone(), cx);
                }))
                .into_any_element()
        });
        let rows = rows.collect::<Vec<_>>();
        let volume = (bus == Bus::Headphones && self.outputs.has_headphones()).then(|| {
            let volume = self.slider(Control::HeadphoneVolume, "Volume", theme::muted(), cx);
            div()
                .px_2()
                .pt_2()
                .pb_1()
                .mb_1()
                .border_b(px(HAIRLINE))
                .border_color(theme::handle())
                .child(volume)
        });
        floating()
            .mt_1()
            .p_1()
            .w(px(280.0))
            .children(volume)
            .children(rows)
            .when(is_open, |menu| {
                menu.occlude()
                    .on_mouse_down_out(cx.listener(move |view, _, _, cx| {
                        // Its own button closes it too, and must not find it already closed.
                        if view.hovered != Some(Control::Output(bus)) {
                            view.menu = None;
                            cx.notify();
                        }
                    }))
            })
    }
}
