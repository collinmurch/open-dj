//! What the pane at the bottom shows, and the tabs that choose it.

use crate::{
    Control, DjView,
    layout::Pane,
    theme,
    widgets::{SEPARATOR, icon, separator},
};
use gpui::{Context, MouseButton, Role, SharedString, div, prelude::*, px};

const GAP: f32 = 2.0;
const MARGIN: f32 = 6.0;
/// Enough to show every tab.
pub const LEAST_HEIGHT: f32 = 2.0 * MARGIN + 3.0 * TAB + 3.0 * GAP + SEPARATOR;
const TAB: f32 = 26.0;
const ICON: f32 = 14.0;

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

    /// Whether it is only there for as long as what it shows is.
    fn is_passing(self) -> bool {
        match self {
            Self::Music | Self::Mixes => false,
            Self::Performance => true,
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
            chosen if self.has_tab(chosen) => chosen,
            _ => self.tabs.before,
        }
    }

    pub(crate) fn has_tab(&self, tab: Tab) -> bool {
        match tab {
            Tab::Music | Tab::Mixes => true,
            Tab::Performance => self.page().is_some(),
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
        self.open_pane(Pane::Library, cx);
        self.choose_tab(tab, cx);
    }

    /// The words on a tab. A performance goes by the name of its mix.
    pub(crate) fn tab_label(&self, tab: Tab) -> SharedString {
        let page = self.page().filter(|_| tab == Tab::Performance);
        page.map_or(tab.title().into(), |page| page.name.clone())
    }

    /// To be called before drawing. Returns whether the list has scrolled since the last time.
    pub(crate) fn advance_list(&mut self, height: f32) -> bool {
        match self.tab() {
            Tab::Music => self.music.advance(height, &self.motion),
            Tab::Mixes => self.mixes.advance(height, &self.motion),
            Tab::Performance => self.follow_mix(height),
        }
    }

    /// What the chosen tab is for.
    pub(crate) fn list(&self, has_moved: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (list, mark) = match self.tab() {
            Tab::Music => (self.browser_panel(cx), None),
            Tab::Mixes => (self.mixes_panel(cx), None),
            Tab::Performance => {
                let now = self.line_now().map(|line| line - 1);
                (self.mix_panel(cx).into_any_element(), now)
            }
        };
        div()
            .id("list")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .on_scroll(cx.listener(|view, _, _, cx| view.scrolled_by_hand(cx)))
            .child(list)
            .children(self.scrollbar(has_moved, mark, cx))
    }

    fn eject_tab_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const AROUND: f32 = 3.0;

        let control = Control::EjectTab;
        self.worked(control, Role::Button, cx)
            .flex_none()
            // What is on it is as far in as the icon at the other end.
            .m(px(-AROUND))
            .p(px(AROUND))
            .rounded(theme::SLIGHTLY_ROUND)
            .bg(self.shade(control, theme::handle().opacity(0.0), theme::handle()))
            .child(icon("eject", ICON, theme::text()))
            // It is not the tab that is pressed.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|view, _, _, cx| view.eject_mix(cx)))
    }

    fn tab_row(&self, tab: Tab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
        let eject = !self.is_closed(Control::EjectTab) && tab == Tab::Performance;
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
            .child(icon(tab.icon(), ICON, ink))
            .child(div().flex_1().truncate().child(label))
            .children(eject.then(|| self.eject_tab_button(cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| view.press(control, cx)),
            )
    }

    /// The tabs that are always there, and under a line of their own, those that come and go.
    pub(crate) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tabs = Tab::ALL.into_iter().filter(|tab| self.has_tab(*tab));
        let (passing, lasting) = tabs.partition::<Vec<_>, _>(|tab| tab.is_passing());
        let mut rows = |tabs: Vec<Tab>| {
            let rows = tabs.into_iter().map(|tab| self.tab_row(tab, cx));
            rows.collect::<Vec<_>>()
        };
        div()
            .id("tabs")
            .role(Role::TabList)
            .size_full()
            .p(px(MARGIN))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(rows(lasting))
            .when(!passing.is_empty(), |column| column.child(separator()))
            .children(rows(passing))
    }
}
