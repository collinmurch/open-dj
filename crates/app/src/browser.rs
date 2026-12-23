use crate::{
    Bus, Control, DeckControl, DjView,
    keys::{self, KeyAction},
    theme,
    widgets::{HEADING, clock, icon, key_hint, number, panel},
};
use engine::DeckId;
use gpui::{
    Anchor, AnyElement, ClickEvent, Context, FontWeight, MouseButton, SharedString, Window,
    anchored, deferred, div, prelude::*, px, uniform_list,
};
use library::Entry;
use std::ops::Range;

/// A library row in the user's hand, on its way to a deck.
#[derive(Clone, Debug)]
pub struct Carried(pub Entry);

impl Render for Carried {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(320.0))
            .px_3()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(theme::muted())
            .bg(theme::hovered())
            .text_color(theme::text())
            .text_size(px(14.0))
            .font_family(theme::TEXT_FONT)
            .child(div().truncate().child(self.0.title.clone()))
    }
}

impl DjView {
    pub(crate) fn browser_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = uniform_list(
            "library",
            self.entries.len(),
            cx.processor(|view, rows: Range<usize>, _, cx| {
                rows.map(|index| view.row(index, cx)).collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let empty = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme::muted())
            .child("Open a folder of music to begin");
        let is_open = self.panels().library_open;
        panel()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.browser_heading(cx))
            .when(is_open, |panel| {
                panel.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .map(|body| match self.entries.is_empty() {
                            true => body.child(empty),
                            false => body.child(list),
                        }),
                )
            })
    }

    pub(crate) fn browser_heading(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Without its rows, the library still shows which track would be loaded.
        let selected = self.selected().filter(|_| !self.panels().library_open);
        let (words, color) = match (&self.status, selected) {
            (Some(_), _) => (self.message(), theme::warning()),
            (None, Some(entry)) => (entry.title.clone().into(), theme::text()),
            (None, None) => (self.message(), theme::muted()),
        };
        let open = self
            .toolbar_button(Control::OpenFolder, "folder", "Open folder".into(), cx)
            .on_click(cx.listener(|view, _, _, cx| view.choose_folder(cx)));
        let stop = self.is_showing_mix().then(|| {
            self.toolbar_button(Control::StopMix, "pause", "Stop mix".into(), cx)
                .on_click(cx.listener(|view, _, _, cx| view.stop_performing(cx)))
        });
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(open)
            .children(stop)
            .child(
                div()
                    .flex_1()
                    .px_2()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(color)
                    .child(words),
            )
            .child(self.output_menu(Bus::Main, "speaker", cx))
            .child(self.output_menu(Bus::Headphones, "headphones", cx))
    }

    fn toolbar_button(
        &self,
        control: Control,
        name: &'static str,
        label: SharedString,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        self.area(control, cx)
            .h(px(HEADING))
            .max_w(px(260.0))
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .rounded_md()
            .cursor_pointer()
            .text_size(px(12.0))
            .bg(theme::raised())
            .hover(|style| style.bg(theme::hovered()))
            .child(icon(name, 13.0, theme::muted()))
            .child(div().truncate().child(label))
    }

    fn output_menu(
        &self,
        bus: Bus,
        name: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_open = self.menu == Some(bus);
        let button = self
            .toolbar_button(Control::Output(bus), name, self.outputs.current(bus), cx)
            .child(icon("chevron", 10.0, theme::muted()))
            .when(is_open, |button| button.bg(theme::hovered()))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.menu = (view.menu != Some(bus)).then_some(bus);
                cx.notify();
            }));
        let menu = is_open.then(|| {
            let choices = self.outputs.choices(bus).into_iter().enumerate();
            let rows = choices.map(|(index, choice)| {
                let mark = match choice.is_chosen {
                    true => icon("check", 12.0, theme::text()).into_any_element(),
                    false => div().w(px(12.0)).into_any_element(),
                };
                let outlet = choice.outlet;
                self.area(Control::Choice(index), cx)
                    .h(px(28.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::hovered()))
                    .child(mark)
                    .child(div().truncate().child(choice.label))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.menu = None;
                        view.choose_output(bus, outlet.clone(), cx);
                    }))
            });
            let rows = rows.collect::<Vec<_>>();
            let list = div()
                .occlude()
                .mt_1()
                .p_1()
                .w(px(280.0))
                .rounded_md()
                .border_1()
                .border_color(theme::hovered())
                .bg(theme::raised())
                .text_size(px(12.0))
                .children(rows)
                .on_mouse_down_out(cx.listener(move |view, _, _, cx| {
                    // Its own button closes it too, and must not find it already closed.
                    if view.hovered != Some(Control::Output(bus)) {
                        view.menu = None;
                        cx.notify();
                    }
                }));
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(8.0))
                    .child(list),
            )
        });
        div()
            .relative()
            .child(button)
            .child(div().absolute().bottom_0().right_0().children(menu))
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
        self.area(Control::Row(index), cx)
            .h(px(30.0))
            .w_full()
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded_md()
            .cursor_pointer()
            .when(selected, |row| row.bg(theme::raised()))
            .hover(|style| style.bg(theme::hovered()))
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
        let (background, ink) = match lit {
            true => (accent, theme::background()),
            false => (accent.opacity(0.2), accent),
        };
        let key = keys::key_for(control, self.chord).filter(|_| index == self.selected);
        let name = ["Load A", "Load B"][id as usize];
        self.area(control, cx)
            .h(px(22.0))
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .rounded_md()
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(background)
            .text_color(ink)
            .hover(|style| style.bg(accent).text_color(theme::background()))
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
