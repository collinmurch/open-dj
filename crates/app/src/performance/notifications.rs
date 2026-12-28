//! What the user is notified of about the mix being performed.

use super::Performance;
use crate::{
    Control, DjView,
    layout::Pane,
    notifications::{Notification, Topic},
    tabs::Tab,
};

pub(super) const MIX_FILE: Topic = Topic("mix file");
const BOARD: Topic = Topic("board");

pub(super) fn changes_loaded() -> Notification {
    Notification::new(MIX_FILE, "Changes loaded")
}

fn file_changed() -> Notification {
    let changed = Notification::new(MIX_FILE, "File has changed");
    changed.with_button(Control::LoadChanges, "reload", DjView::load_changes)
}

fn board_changed() -> Notification {
    let changed = Notification::new(BOARD, "Board has changed");
    changed.with_button(Control::ResetMix, "back", DjView::reset_to_mix)
}

impl DjView {
    /// Only over the text of the mix, so that they never stay in front of the music or the decks.
    pub(crate) fn mix_notifications(&self) -> impl Iterator<Item = Notification> + use<> {
        let is_shown = self.arrangement.is_open(Pane::Library) && self.tab() == Tab::Performance;
        let performance = self.performance.as_ref();
        let has_offer = performance.is_some_and(Performance::has_offer);
        let file = (is_shown && has_offer).then(file_changed);
        let board = (is_shown && self.has_strayed()).then(board_changed);
        file.into_iter().chain(board)
    }
}
