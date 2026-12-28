//! Notifications at the bottom right of the window, each with a button if there is something to decide.
//!
//! To tell the user what has just happened, call `notify`: it shows for a while. To show something for as long as
//! it is true, add it to `lasting`, which is asked for every frame. Such a notification can never be out of date.

use crate::{
    Control, DjView, theme,
    widgets::{Face, floating},
};
use gpui::{Context, Div, SharedString, Styled, Task, div, prelude::*, px};
use std::time::Duration;

const SHOWN: Duration = Duration::from_secs(3);

/// What a notification is about. Only one is shown about each, so a new one replaces the last.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Topic(pub(crate) &'static str);

#[derive(Clone)]
pub(crate) struct Notification {
    topic: Topic,
    words: SharedString,
    button: Option<Button>,
}

#[derive(Clone, Copy)]
struct Button {
    /// Its title is on the button.
    control: Control,
    icon: &'static str,
    press: fn(&mut DjView, &mut Context<DjView>),
}

impl Notification {
    pub(crate) fn new(topic: Topic, words: impl Into<SharedString>) -> Self {
        Self {
            topic,
            words: words.into(),
            button: None,
        }
    }

    pub(crate) fn with_button(
        mut self,
        control: Control,
        icon: &'static str,
        press: fn(&mut DjView, &mut Context<DjView>),
    ) -> Self {
        self.button = Some(Button {
            control,
            icon,
            press,
        });
        self
    }
}

/// Those shown for a while, each with the timer that ends it.
#[derive(Default)]
pub(crate) struct Notifications(Vec<(Notification, Task<()>)>);

impl DjView {
    /// Shows a notification for a while.
    pub(crate) fn notify(&mut self, notification: Notification, cx: &mut Context<Self>) {
        let topic = notification.topic;
        self.dismiss(topic, cx);
        let timer = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(SHOWN).await;
            view.update(cx, |view, cx| view.dismiss(topic, cx)).ok();
        });
        self.notifications.0.push((notification, timer));
    }

    /// Hides what `notify` has shown about a topic.
    pub(crate) fn dismiss(&mut self, topic: Topic, cx: &mut Context<Self>) {
        self.notifications
            .0
            .retain(|(shown, _)| shown.topic != topic);
        cx.notify();
    }

    /// Everything to show for as long as it is true, from each part of the app.
    fn lasting(&self) -> impl Iterator<Item = Notification> + use<> {
        self.mix_notifications()
    }

    /// From the top. One that is true now comes before one about the same that was.
    fn shown_notifications(&self) -> Vec<Notification> {
        let mut shown = self.lasting().collect::<Vec<_>>();
        for (notification, _) in &self.notifications.0 {
            if shown.iter().all(|other| other.topic != notification.topic) {
                shown.push(notification.clone());
            }
        }
        shown
    }

    /// Whether a notification has this button.
    pub(crate) fn is_offered(&self, control: Control) -> bool {
        let shown = self.shown_notifications();
        let mut buttons = shown.iter().filter_map(|shown| shown.button);
        buttons.any(|button| button.control == control)
    }

    /// The words of every notification, from the top. `None` without any.
    pub fn notified(&self) -> Option<String> {
        let shown = self.shown_notifications();
        let words = shown.iter().map(|shown| shown.words.as_ref());
        let words = words.collect::<Vec<_>>();
        (!words.is_empty()).then(|| words.join(", "))
    }

    pub(crate) fn notification_stack(&self, cx: &mut Context<Self>) -> Div {
        let boxes = self.shown_notifications().into_iter();
        let boxes = boxes.map(|shown| self.notification(shown, cx));
        div()
            .absolute()
            .bottom(px(theme::INSET))
            .right(px(theme::INSET))
            .flex()
            .flex_col()
            .items_end()
            .gap_2()
            .children(boxes.collect::<Vec<_>>())
    }

    fn notification(&self, shown: Notification, cx: &mut Context<Self>) -> Div {
        let button = shown.button.map(|button| {
            let face = Face::Both(button.icon, button.control.title().into());
            let color = self.shade(button.control, theme::hovered(), theme::handle());
            self.plain_button(button.control, face, cx)
                .bg(color)
                .on_click(cx.listener(move |view, _, _, cx| (button.press)(view, cx)))
        });
        floating()
            // What is behind it cannot be clicked by mistake.
            .occlude()
            .h(theme::NOTIFICATION)
            .px_3()
            .when(button.is_some(), Styled::pr_1)
            .flex()
            .items_center()
            .gap_3()
            .child(div().text_color(theme::muted()).child(shown.words))
            .children(button)
    }
}
