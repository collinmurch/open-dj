//! Playing and pausing everything at once: from the title bar, the menu bar or a media key.

use crate::{Control, DjView, tabs::Tab, widgets::Face};
use desktop::{Desktop, MediaKey, NowPlaying};
use engine::{Command, DeckId};
use futures_channel::mpsc;
use gpui::{Context, SharedString, Task, prelude::*};
use std::{sync::Arc, time::Duration};

/// Long enough for the engine to have done as it was told.
const SOON: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Playback {
    Playing,
    /// With something to go on with.
    Paused,
    Stopped,
}

/// The rest of macOS, and what it has been told.
pub(crate) struct System {
    pub(crate) desktop: Arc<dyn Desktop>,
    /// What it was last told is playing.
    told: Option<NowPlaying>,
    telling: Task<()>,
    keys: Task<()>,
}

impl System {
    pub(crate) fn new(desktop: Arc<dyn Desktop>) -> Self {
        Self {
            desktop,
            told: None,
            telling: Task::ready(()),
            keys: Task::ready(()),
        }
    }
}

impl DjView {
    /// Of the mix being performed, or else of the decks.
    pub(crate) fn playback(&self) -> Playback {
        let mut decks = self.snapshot.decks.iter();
        let (is_playing, is_paused) = match self.is_performing() {
            true => {
                let is_paused = self.is_performance_paused();
                (!is_paused, is_paused)
            }
            false => (
                decks.clone().any(|deck| deck.playing && !deck.listening),
                decks.any(|deck| deck.resumes),
            ),
        };
        match (is_playing, is_paused) {
            (true, _) => Playback::Playing,
            (false, true) => Playback::Paused,
            (false, false) => Playback::Stopped,
        }
    }

    pub(crate) fn play_or_pause(&mut self, cx: &mut Context<Self>) {
        let playback = self.playback();
        match playback {
            Playback::Playing => self.send(Command::Pause, cx),
            // Until a mix is ready, there is only what was on the decks before to go on with.
            Playback::Paused if self.is_opening_mix() => {}
            Playback::Paused => self.send(Command::Resume, cx),
            Playback::Stopped if self.tab() == Tab::Mixes => self.play_selected_mix(cx),
            Playback::Stopped => {}
        }
        self.open_paused(playback == Playback::Playing);
        // Nothing is drawn while the window is out of sight.
        self.system.telling = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(SOON).await;
            view.update(cx, |view, _| {
                view.snapshot = view.remote.snapshot();
                view.tell_desktop();
            })
            .ok();
        });
    }

    /// What pressing it would do.
    pub(crate) fn play_or_pause_label(&self) -> SharedString {
        match self.playback() {
            Playback::Playing => "Pause".into(),
            Playback::Paused | Playback::Stopped => "Play".into(),
        }
    }

    pub(crate) fn play_or_pause_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let playback = self.playback();
        let icon = match playback {
            Playback::Playing => "pause",
            Playback::Paused | Playback::Stopped => "play",
        };
        let has_mix = self.tab() == Tab::Mixes && self.mixes.list.selected().is_some();
        let is_idle = playback == Playback::Stopped && !has_mix;
        self.plain_button(Control::PlayAll, Face::Icon(icon), cx)
            .aria_label(self.play_or_pause_label())
            .when(is_idle, |button| button.opacity(0.4))
            .on_click(cx.listener(|view, _, _, cx| view.play_or_pause(cx)))
    }

    /// Does as the media keys say, from now on.
    pub(crate) fn hear_media_keys(&mut self, cx: &mut Context<Self>) {
        let (sender, mut keys) = mpsc::unbounded();
        self.system.desktop.hear_keys(Box::new(move |key| {
            // Without a window there is nobody to tell.
            sender.unbounded_send(key).ok();
        }));
        self.system.keys = cx.spawn(async move |view, cx| {
            while let Ok(key) = keys.recv().await {
                if view.update(cx, |view, cx| view.media_key(key, cx)).is_err() {
                    return;
                }
            }
        });
    }

    fn media_key(&mut self, key: MediaKey, cx: &mut Context<Self>) {
        self.snapshot = self.remote.snapshot();
        let is_playing = self.playback() == Playback::Playing;
        match key {
            MediaKey::Play if is_playing => {}
            MediaKey::Pause if !is_playing => {}
            MediaKey::Play | MediaKey::Pause | MediaKey::PlayPause => self.play_or_pause(cx),
        }
    }

    /// Tells the system what is playing, if that has changed.
    pub(crate) fn tell_desktop(&mut self) {
        let playback = self.playback();
        let playing = (playback != Playback::Stopped).then(|| NowPlaying {
            title: self.now_playing(),
            is_paused: playback == Playback::Paused,
        });
        if self.system.told != playing {
            self.system.desktop.show(playing.as_ref());
            self.system.told = playing;
        }
    }

    /// The name of the mix, or of what is on the decks.
    fn now_playing(&self) -> String {
        if let Some(page) = self.page() {
            return page.name.to_string();
        }
        let decks = DeckId::ALL.map(|id| self.snapshot.deck(id));
        let heard = decks
            .into_iter()
            .filter(|deck| deck.playing || deck.resumes);
        let titles = heard.filter_map(|deck| Some(self.title_of(deck.track?).to_string()));
        titles.collect::<Vec<_>>().join(" / ")
    }
}
