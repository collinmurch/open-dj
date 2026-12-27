//! What went wrong lately, or else what is still to be done.

use crate::DjView;
use gpui::{Context, SharedString, Task};
use std::time::Duration;

const SHOWN_SECONDS: u64 = 8;

#[derive(Debug)]
pub(crate) struct Status {
    problem: Option<SharedString>,
    _timer: Task<()>,
}

impl Status {
    pub(crate) fn new() -> Self {
        Self {
            problem: None,
            _timer: Task::ready(()),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.problem = None;
    }
}

impl DjView {
    /// Tells the user something went wrong, for a while.
    pub(crate) fn report(&mut self, problem: impl Into<anyhow::Error>, cx: &mut Context<Self>) {
        self.status.problem = Some(format!("{:#}", problem.into()).into());
        self.status._timer = cx.spawn(async move |view, cx| {
            let wait = Duration::from_secs(SHOWN_SECONDS);
            cx.background_executor().timer(wait).await;
            view.update(cx, |view, cx| {
                view.status.clear();
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// What went wrong lately.
    pub fn problem(&self) -> Option<SharedString> {
        self.status.problem.clone()
    }

    /// The line at the top: a problem, or else what is still to be done.
    pub fn message(&self) -> SharedString {
        if let Some(status) = &self.status.problem {
            return status.clone();
        }
        match self.music.unread() {
            0 => "".into(),
            unread => format!("Reading {unread} more…").into(),
        }
    }
}
