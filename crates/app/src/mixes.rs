//! The mixes there are to perform, in a list like that of the music.

use crate::{
    Control, DjView,
    browser::{ROW, nothing},
    dragging::Carried,
    keys::{self, KeyAction},
    scroll::{MARGIN, Scroll},
    theme,
    widgets::key_hint,
};
use gpui::{
    AnyElement, ClickEvent, Context, MouseButton, SharedString, Task, div, prelude::*, px,
    uniform_list,
};
use library::MixFile;
use std::ops::Range;

pub(crate) struct Mixes {
    pub(crate) files: Vec<MixFile>,
    pub(crate) selected: usize,
    pub(crate) scroll: Scroll,
    /// Looking for them.
    finding: Task<()>,
}

impl Mixes {
    pub(crate) fn new() -> Self {
        Self {
            files: Vec::new(),
            selected: 0,
            scroll: Scroll::new(ROW),
            finding: Task::ready(()),
        }
    }

    pub(crate) fn selected(&self) -> Option<&MixFile> {
        self.files.get(self.selected)
    }

    /// Keeps the same one selected, if it is still there.
    fn replace(&mut self, files: Vec<MixFile>) {
        let selected = self.selected().map(|mix| &mix.path);
        let same = files.iter().position(|mix| Some(&mix.path) == selected);
        let last = files.len().saturating_sub(1);
        self.selected = same.unwrap_or(self.selected.min(last));
        self.files = files;
    }

    pub(crate) fn count(&self) -> SharedString {
        match self.files.len() {
            0 => "".into(),
            1 => "1 mix".into(),
            count => format!("{count} mixes").into(),
        }
    }
}

impl DjView {
    /// By name, in order.
    pub fn mixes(&self) -> impl Iterator<Item = &str> {
        self.mixes.files.iter().map(|mix| mix.name.as_str())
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
                let files = found.unwrap_or_else(|error| {
                    view.report(error, cx);
                    Vec::new()
                });
                view.mixes.replace(files);
                cx.notify();
            })
            .ok();
        });
    }

    pub(crate) fn play_selected_mix(&mut self, cx: &mut Context<Self>) {
        if let Some(mix) = self.mixes.selected() {
            self.open_mix(mix.path.clone(), cx);
        }
    }

    pub(crate) fn edit_selected_mix(&mut self, cx: &mut Context<Self>) {
        if let Some(mix) = self.mixes.selected() {
            self.edit(mix.path.clone(), cx);
        }
    }

    pub(crate) fn mixes_panel(
        &self,
        has_moved: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let list = uniform_list(
            "mixes",
            self.mixes.files.len(),
            cx.processor(|view, rows: Range<usize>, _, cx| {
                rows.map(|index| view.mix_file_row(index, cx)).collect()
            }),
        )
        .track_scroll(&self.mixes.scroll.handle)
        .py(px(MARGIN))
        .size_full();
        div()
            .relative()
            .size_full()
            .map(|body| match self.mixes.files.is_empty() {
                true => body.child(nothing("There are no mixes in the folder in your settings")),
                false => body.child(list),
            })
            .children(self.scrollbar(has_moved, None, cx))
    }

    fn mix_file_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let mix = &self.mixes.files[index];
        let control = Control::Mix(index);
        let is_selected = index == self.mixes.selected;
        let is_in_hand = self.is_row_in_hand(control, is_selected);
        let buttons = is_in_hand.then(|| {
            [(Control::PlayMix, "Play"), (Control::EditMix, "Edit")].map(|(button, name)| {
                self.row_button(button, name, false, theme::text(), None, cx)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _, _, cx| {
                            cx.stop_propagation();
                            view.press(control, cx);
                            view.press(button, cx);
                        }),
                    )
            })
        });
        let browse = keys::key_that(self.chord, |action| action == KeyAction::Browse)
            .filter(|_| is_selected)
            .map(|key| key_hint(key, theme::muted()));
        self.list_row(control, ROW, is_selected, cx)
            .aria_label(mix.name.clone())
            .gap_3()
            // Clear of the scrollbar.
            .pr(px(2.0 * theme::INSET))
            .child(div().flex_1().truncate().child(mix.name.clone()))
            .children(browse)
            .children(buttons.into_iter().flatten())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| view.press(control, cx)),
            )
            .on_click(cx.listener(|view, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    view.play_selected_mix(cx);
                }
            }))
            .on_drag(Carried::Mix(mix.clone()), |carried, _, _, cx| {
                cx.new(|_| carried.clone())
            })
            .into_any_element()
    }
}
