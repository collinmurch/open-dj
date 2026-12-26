//! What the pane at the bottom shows, and the tabs that choose it.

use crate::{
    Control, DjView,
    theme::{self, HAIRLINE},
    widgets::icon,
};
use gpui::{Context, MouseButton, Role, SharedString, div, prelude::*, px};

const WIDTH: f32 = 168.0;
const GAP: f32 = 2.0;
const MARGIN: f32 = 6.0;
/// Enough to show every tab.
pub const LEAST_HEIGHT: f32 = 2.0 * MARGIN + 3.0 * TAB + 2.0 * GAP;
const TAB: f32 = 26.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Music,
    Mixes,
    /// The text of the mix being performed. It is there only as long as the mix is.
    Performance,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Music, Self::Mixes, Self::Performance];

    pub fn name(self) -> &'static str {
        match self {
            Self::Music => "tab.music",
            Self::Mixes => "tab.mixes",
            Self::Performance => "tab.performance",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::Mixes => "Mixes",
            Self::Performance => "Performance",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Mixes => "mix",
            Self::Performance => "speaker",
        }
    }
}

/// Which tab was chosen last, and which to go back to once a performance is over.
#[derive(Clone, Copy, Debug)]
pub struct Tabs {
    chosen: Tab,
    before: Tab,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            chosen: Tab::Music,
            before: Tab::Music,
        }
    }
}

impl Tabs {
    fn choose(&mut self, tab: Tab) {
        if self.chosen != Tab::Performance {
            self.before = self.chosen;
        }
        self.chosen = tab;
    }
}

impl DjView {
    /// The one that is shown.
    pub fn tab(&self) -> Tab {
        match self.tabs.chosen {
            Tab::Performance if self.page().is_none() => self.tabs.before,
            chosen => chosen,
        }
    }

    pub(crate) fn choose_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tabs.choose(tab);
        if tab == Tab::Mixes {
            self.find_mixes(cx);
        }
        cx.notify();
    }

    /// As `choose_tab`, and opens the pane if it is closed.
    pub(crate) fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.open_library(cx);
        self.choose_tab(tab, cx);
    }

    /// The words on a tab. A performance goes by the name of its mix.
    pub(crate) fn tab_label(&self, tab: Tab) -> SharedString {
        let page = self.page().filter(|_| tab == Tab::Performance);
        page.map_or(tab.title().into(), |page| page.name.clone())
    }

    pub(crate) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tabs = Tab::ALL
            .into_iter()
            .filter(|tab| *tab != Tab::Performance || self.page().is_some());
        let tabs = tabs.map(|tab| {
            let control = Control::Tab(tab);
            let is_shown = self.tab() == tab;
            let background = match is_shown {
                true => theme::selected(),
                false => self.shade(control, theme::pane(), theme::row_hovered()),
            };
            let ink = if is_shown {
                theme::text()
            } else {
                theme::muted()
            };
            let label = self.tab_label(tab);
            self.area(control, cx)
                .role(Role::Tab)
                .aria_label(label.clone())
                .aria_selected(is_shown)
                .flex_none()
                .h(px(TAB))
                .px_2()
                .flex()
                .items_center()
                .gap_2()
                .rounded(theme::ROUND)
                .bg(background)
                .child(icon(tab.icon(), 14.0, ink))
                .child(div().truncate().child(label))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, _, cx| view.press(control, cx)),
                )
        });
        div()
            .id("tabs")
            .role(Role::TabList)
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .p(px(MARGIN))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .border_r(px(HAIRLINE))
            .border_color(theme::hairline())
            .children(tabs.collect::<Vec<_>>())
    }
}
