//! Lists that one thing is selected in: the music, and the mixes. They look and work alike.

use crate::{
    Control, DjView,
    keys::{self, KeyAction},
    motion::Motion,
    scroll::{MARGIN, Scroll},
    theme,
    widgets::key_hint,
};
use gpui::{
    AnyElement, Context, Div, MouseButton, Pixels, SharedString, Stateful, div, prelude::*, px,
    uniform_list,
};
use library::{Entry, MixFile};
use std::{ops::Range, path::Path};

const ROW: Pixels = px(30.0);

/// What a list can be of.
pub(crate) trait Listed {
    fn name(&self) -> &str;
    fn path(&self) -> &Path;
}

impl Listed for Entry {
    fn name(&self) -> &str {
        &self.title
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Listed for MixFile {
    fn name(&self) -> &str {
        &self.name
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

pub(crate) struct List<T> {
    pub(crate) items: Vec<T>,
    selected: usize,
    pub(crate) scroll: Scroll,
}

impl<T: Listed> List<T> {
    pub(crate) fn new() -> Self {
        Self {
            items: Vec::new(),
            selected: 0,
            scroll: Scroll::new(ROW),
        }
    }

    pub(crate) fn selected(&self) -> Option<&T> {
        self.items.get(self.selected)
    }

    pub(crate) fn is_selected(&self, index: usize) -> bool {
        self.selected == index
    }

    pub(crate) fn name(&self, index: usize) -> Option<SharedString> {
        Some(self.items.get(index)?.name().to_owned().into())
    }

    pub(crate) fn selected_name(&self) -> Option<SharedString> {
        self.name(self.selected)
    }

    pub(crate) fn select(&mut self, index: usize) {
        self.selected = index;
    }

    /// Selects one that may be out of sight.
    pub(crate) fn go_to(&mut self, index: usize) {
        self.selected = index;
        self.scroll.reveal(index);
    }

    pub(crate) fn move_by(&mut self, rows: isize) {
        let last = self.items.len().saturating_sub(1);
        self.go_to(self.selected.saturating_add_signed(rows).min(last));
    }

    /// Keeps the same one selected, if it is still there.
    pub(crate) fn replace(&mut self, items: Vec<T>) {
        let selected = self.selected().map(T::path);
        let same = items.iter().position(|item| Some(item.path()) == selected);
        let last = items.len().saturating_sub(1);
        self.selected = same.unwrap_or(self.selected.min(last));
        self.items = items;
    }

    /// To be called before drawing. Returns whether it has scrolled since the last time.
    pub(crate) fn advance(&mut self, height: f32, motion: &Motion) -> bool {
        self.scroll.advance(self.items.len(), height, motion)
    }
}

impl DjView {
    /// Every row of a list, or if it has none, `why`.
    pub(crate) fn list_panel<T>(
        &self,
        name: &'static str,
        list: &List<T>,
        why: &'static str,
        row: fn(&Self, usize, &mut Context<Self>) -> AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if list.items.is_empty() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::muted())
                .child(why)
                .into_any_element();
        }
        let rows = cx.processor(move |view, rows: Range<usize>, _, cx| {
            rows.map(|index| row(view, index, cx)).collect()
        });
        uniform_list(name, list.items.len(), rows)
            .track_scroll(&list.scroll.handle)
            .py(px(MARGIN))
            .size_full()
            .into_any_element()
    }

    /// The part of a row that every list has: its name, and beside the selected one, the key that moves
    /// the selection.
    pub(crate) fn item_row<T: Listed>(
        &self,
        control: Control,
        item: &T,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = SharedString::from(item.name().to_owned());
        let browse = keys::key_that(self.hands.chord, |action| action == KeyAction::Browse)
            .filter(|_| is_selected)
            .map(|key| key_hint(key, theme::muted()));
        self.list_row(control, ROW, is_selected, cx)
            .aria_label(name.clone())
            .gap_3()
            // Clear of the scrollbar.
            .pr(px(2.0 * theme::INSET))
            .child(div().flex_1().truncate().child(name))
            .children(browse)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| view.press(control, cx)),
            )
    }
}
