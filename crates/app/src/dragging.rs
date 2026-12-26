//! What can be dragged, within the window or from the Finder, and where it can be dropped.

use crate::{
    DjView,
    layout::{BAR, Panels},
    theme,
    widgets::{floating, ring},
};
use engine::DeckId;
use gpui::{Context, Div, DragMoveEvent, ExternalPaths, Stateful, Window, div, prelude::*, px};
use library::{Entry, MixFile};

/// A row in the user's hand.
#[derive(Clone, Debug)]
pub enum Carried {
    /// On its way to a deck.
    Track(Entry),
    Mix(MixFile),
}

impl Render for Carried {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let name = match self {
            Self::Track(entry) => entry.title.clone(),
            Self::Mix(mix) => mix.name.clone(),
        };
        floating()
            .max_w(px(320.0))
            .px_3()
            .py_1()
            .text_color(theme::text())
            .text_size(theme::BODY)
            .font_family(theme::TEXT_FONT)
            .child(div().truncate().child(name))
    }
}

/// What is being dragged, which decides where it can go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cargo {
    /// Goes on a deck.
    Music,
    /// Takes over both decks.
    Mix,
}

impl From<&Carried> for Cargo {
    fn from(carried: &Carried) -> Self {
        match carried {
            Carried::Track(_) => Self::Music,
            Carried::Mix(_) => Self::Mix,
        }
    }
}

impl From<&ExternalPaths> for Cargo {
    fn from(files: &ExternalPaths) -> Self {
        match files.paths().iter().any(|path| library::is_mix(path)) {
            true => Self::Mix,
            false => Self::Music,
        }
    }
}

impl DjView {
    /// Makes the whole window notice what is dragged over it, and take files wherever they are dropped.
    pub(crate) fn take_drops(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.on_drag_move(cx.listener(|view, event: &DragMoveEvent<Carried>, _, cx| {
            view.notice(event.drag(cx).into(), cx);
        }))
        .on_drag_move(
            cx.listener(|view, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                view.notice(event.drag(cx).into(), cx);
            }),
        )
        .on_drop(cx.listener(|view, dropped: &ExternalPaths, _, cx| {
            view.open_paths(dropped.paths(), None, cx);
        }))
    }

    fn notice(&mut self, cargo: Cargo, cx: &mut Context<Self>) {
        if self.cargo.replace(cargo) != Some(cargo) {
            cx.notify();
        }
    }

    /// Over a deck while music is dragged, to load it by dropping it there.
    pub(crate) fn deck_drop_target(&self, id: DeckId, cx: &mut Context<Self>) -> Option<Div> {
        let accent = theme::accent(id);
        (self.cargo == Some(Cargo::Music)).then(|| {
            ring(accent.opacity(0.35), px(0.0))
                .drag_over::<Carried>(move |style, _, _, _| style.border_color(accent))
                .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(accent))
                .on_drop(cx.listener(move |view, carried: &Carried, _, cx| {
                    if let Carried::Track(entry) = carried {
                        view.load(id, entry.clone(), cx);
                    }
                }))
                .on_drop(cx.listener(move |view, dropped: &ExternalPaths, _, cx| {
                    view.open_paths(dropped.paths(), Some(id), cx);
                }))
        })
    }

    /// Over everything but the list while a mix is dragged, to perform it by dropping it there.
    pub(crate) fn mix_drop_target(&self, panels: &Panels, cx: &mut Context<Self>) -> Option<Div> {
        let light = theme::bright();
        (self.cargo == Some(Cargo::Mix)).then(|| {
            ring(light.opacity(0.35), px(0.0))
                .top(px(BAR))
                .bottom_auto()
                .h(px(panels.board()))
                .bg(light.opacity(0.04))
                .drag_over::<Carried>(move |style, _, _, _| {
                    style.border_color(light).bg(light.opacity(0.1))
                })
                .drag_over::<ExternalPaths>(move |style, _, _, _| {
                    style.border_color(light).bg(light.opacity(0.1))
                })
                .on_drop(cx.listener(|view, carried: &Carried, _, cx| {
                    if let Carried::Mix(mix) = carried {
                        view.open_mix(mix.path.clone(), cx);
                    }
                }))
        })
    }
}
