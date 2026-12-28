//! The one open menu, and the items in each control's menu.
//!
//! To give a control a menu, add it to `menu_for`. Menu buttons draw theirs underneath. Any other control's menu
//! opens at the pointer after a right click.

use crate::{
    Bus, Control, DjView,
    actions::{EditMix, EjectMix},
    motion::Glow,
    tabs::Tab,
    theme::{self, HAIRLINE},
    widgets::{floating, icon},
};
use gpui::{
    Action, Anchor, Anchored, AnyElement, Context, Deferred, Div, MouseDownEvent, Pixels, Point,
    Role, SharedString, anchored, deferred, div, prelude::*, px,
};

const ICON: f32 = 12.0;
const LEAST_WIDTH: f32 = 180.0;
/// Menus under a button are all this wide, whatever is in them.
const WIDTH_UNDER: f32 = 280.0;

/// An item in a menu.
pub(crate) struct Item {
    /// Without one, the label still lines up with the others.
    pub(crate) icon: Option<&'static str>,
    pub(crate) label: SharedString,
    pub(crate) action: Box<dyn Action>,
}

impl Item {
    fn new(icon: &'static str, label: &'static str, action: impl Action) -> Self {
        Self {
            icon: Some(icon),
            label: label.into(),
            action: Box::new(action),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Menu {
    of: Control,
    /// Where it was right clicked. `None` if it is under its button.
    at: Option<Point<Pixels>>,
}

#[derive(Debug, Default)]
pub(crate) struct Popup {
    open: Option<Menu>,
    /// The previous menu, while it fades.
    closed: Option<Menu>,
}

impl Popup {
    /// Closes the menu if its control is gone. Call before drawing.
    pub(crate) fn begin(&mut self, is_there: impl Fn(Control) -> bool) {
        if self.of().is_some_and(|control| !is_there(control)) {
            self.close();
        }
    }

    /// The control whose menu is open.
    pub(crate) fn of(&self) -> Option<Control> {
        self.open.map(|menu| menu.of)
    }

    pub(crate) fn open_under(&mut self, control: Control) {
        self.open(control, None);
    }

    fn open(&mut self, of: Control, at: Option<Point<Pixels>>) {
        self.close();
        self.open = Some(Menu { of, at });
        self.closed.take_if(|closed| closed.of == of);
    }

    /// Returns whether one was open.
    pub(crate) fn close(&mut self) -> bool {
        let menu = self.open.take();
        self.closed = menu.or(self.closed);
        menu.is_some()
    }

    fn seen(&self) -> impl Iterator<Item = Menu> + use<> {
        self.closed.into_iter().chain(self.open)
    }
}

impl DjView {
    /// The items in a control's menu. Most controls have none.
    pub(crate) fn menu_for(&self, control: Control) -> Vec<Item> {
        match control {
            Control::Output(bus) => self.outputs.menu(bus),
            Control::Tab(Tab::Performance) => vec![
                Item::new("edit", "Open in Text Editor", EditMix),
                Item::new("eject", "Eject Mix", EjectMix),
            ],
            _ => Vec::new(),
        }
    }

    /// What is above the items, in a menu that has more than items.
    fn menu_head(&self, control: Control, cx: &mut Context<Self>) -> Option<Div> {
        let has_volume =
            control == Control::Output(Bus::Headphones) && self.outputs.has_headphones();
        has_volume.then(|| {
            let volume = self.slider(Control::HeadphoneVolume, "Volume", theme::muted(), cx);
            div()
                .px_2()
                .pt_2()
                .pb_1()
                .mb_1()
                .border_b(px(HAIRLINE))
                .border_color(theme::handle())
                .child(volume)
        })
    }

    /// The label of an item in the open menu.
    pub(crate) fn menu_label(&self, index: usize) -> Option<SharedString> {
        let items = self.menu_for(self.popup.of()?);
        items.into_iter().nth(index).map(|item| item.label)
    }

    pub(crate) fn toggle_menu_under(&mut self, control: Control, cx: &mut Context<Self>) {
        match self.popup.of() == Some(control) {
            true => _ = self.popup.close(),
            false => self.popup.open_under(control),
        }
        cx.notify();
    }

    /// Opens a control's menu after a right click. Without one, the click passes to what is behind it.
    pub(crate) fn right_click(
        &mut self,
        control: Control,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        if !self.menu_for(control).is_empty() {
            self.popup.open(control, Some(event.position));
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Drawn by the button, at its lower right corner.
    pub(crate) fn popup_under(&self, control: Control, cx: &mut Context<Self>) -> Option<Deferred> {
        let mut seen = self.popup.seen();
        let menu = seen.find(|menu| menu.of == control && menu.at.is_none())?;
        let list = self.menu(menu, cx)?.mt_1().w(px(WIDTH_UNDER));
        Some(over_all(anchored().anchor(Anchor::TopRight).child(list)))
    }

    /// Drawn by the window, so that they fade even if their control is gone.
    pub(crate) fn popups_at_pointer(&self, cx: &mut Context<Self>) -> Vec<Deferred> {
        let popups = self.popup.seen().filter_map(|menu| {
            let at = menu.at?;
            let list = self.menu(menu, cx)?.min_w(px(LEAST_WIDTH));
            Some(over_all(anchored().position(at).child(list)))
        });
        popups.collect()
    }

    /// Once closed, the menu can be seen as it fades, but not used.
    fn menu(&self, menu: Menu, cx: &mut Context<Self>) -> Option<Div> {
        let is_open = self.popup.of() == Some(menu.of);
        let glow = self.motion.glow(menu.of, Glow::Open, is_open);
        if glow <= 0.0 {
            return None;
        }
        let items = self.menu_for(menu.of).into_iter().enumerate();
        let items = items.map(|(index, item)| self.menu_item(index, item, is_open, cx));
        let items = items.collect::<Vec<_>>();
        let list = floating()
            .p_1()
            .children(self.menu_head(menu.of, cx))
            .children(items)
            .when(is_open, |list| {
                list.occlude()
                    .on_mouse_down_out(cx.listener(move |view, _, _, cx| {
                        // Its own button closes it too, and must not find it already closed.
                        if menu.at.is_some() || view.pointer.over() != Some(menu.of) {
                            view.popup.close();
                            cx.notify();
                        }
                    }))
            });
        Some(list.opacity(glow))
    }

    fn menu_item(
        &self,
        index: usize,
        item: Item,
        is_open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mark = match item.icon {
            Some(name) => icon(name, ICON, theme::text()).into_any_element(),
            None => div().w(px(ICON)).into_any_element(),
        };
        let row = div()
            .h(theme::BUTTON)
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .rounded(theme::SLIGHTLY_ROUND)
            .child(mark)
            .child(div().truncate().child(item.label));
        if !is_open {
            return row.into_any_element();
        }
        let control = Control::MenuItem(index);
        self.area(control, cx)
            .role(Role::MenuItem)
            .rounded(theme::SLIGHTLY_ROUND)
            // Without a fade, so that two rows never look chosen.
            .when(self.pointer.is_on(control), |area| area.bg(theme::handle()))
            .child(row)
            .on_click(cx.listener(move |view, _, window, cx| {
                view.popup.close();
                window.dispatch_action(item.action.boxed_clone(), cx);
                cx.notify();
            }))
            .into_any_element()
    }
}

/// Drawn above everything else, and kept inside the window.
fn over_all(menu: Anchored) -> Deferred {
    deferred(menu.snap_to_window_with_margin(px(8.0))).with_priority(1)
}
