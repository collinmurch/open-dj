//! The mixes there are to perform.

use crate::{Control, DjView, dragging::Carried, list::List, theme};
use gpui::{AnyElement, ClickEvent, Context, Task, prelude::*};
use library::MixFile;

pub(crate) struct Mixes {
    pub(crate) list: List<MixFile>,
    finding: Task<()>,
}

impl Mixes {
    pub(crate) fn new() -> Self {
        Self {
            list: List::new(),
            finding: Task::ready(()),
        }
    }
}

impl DjView {
    /// By name, in order.
    pub fn mixes(&self) -> impl Iterator<Item = &str> {
        self.mixes.list.items.iter().map(|mix| mix.name.as_str())
    }

    /// Lists every mix in the folder that the settings say, as it is now.
    pub(crate) fn find_mixes(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else {
            return;
        };
        let folder = settings.mixes_folder().to_owned();
        let find = cx.background_spawn(async move { library::find_mixes(&folder) });
        self.mixes.finding = cx.spawn(async move |view, cx| {
            let found = find.await;
            view.update(cx, |view, cx| {
                let mixes = found.unwrap_or_else(|error| {
                    view.report(error, cx);
                    Vec::new()
                });
                view.mixes.list.replace(mixes);
                cx.notify();
            })
            .ok();
        });
    }

    pub(crate) fn play_selected_mix(&mut self, cx: &mut Context<Self>) {
        if let Some(mix) = self.mixes.list.selected() {
            self.play_mix(mix.path.clone(), cx);
        }
    }

    pub(crate) fn edit_selected_mix(&mut self, cx: &mut Context<Self>) {
        if let Some(mix) = self.mixes.list.selected() {
            self.edit(mix.path.clone(), cx);
        }
    }

    pub(crate) fn mixes_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let why = "There are no mixes in the folder in your settings";
        self.list_panel("mixes", &self.mixes.list, why, Self::mix_file_row, cx)
    }

    fn mix_file_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let mix = &self.mixes.list.items[index];
        let control = Control::Mix(index);
        let is_selected = self.mixes.list.is_selected(index);
        let buttons = self.is_row_in_hand(control, is_selected).then(|| {
            [Control::PlayMix, Control::EditMix]
                .map(|button| self.row_button(control, button, false, theme::text(), None, cx))
        });
        self.item_row(control, mix, is_selected, cx)
            .children(buttons.into_iter().flatten())
            .on_click(cx.listener(|view, event: &ClickEvent, _, cx| {
                if event.click_count() == 2
                    && let Some(mix) = view.mixes.list.selected()
                {
                    view.load_mix(mix.path.clone(), cx);
                }
            }))
            .on_drag(Carried::Mix(mix.clone()), |carried, _, _, cx| {
                cx.new(|_| carried.clone())
            })
            .into_any_element()
    }
}
