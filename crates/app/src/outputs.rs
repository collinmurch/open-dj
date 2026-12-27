//! Choosing where sound goes, and keeping it going as devices come and leave.

use crate::{Bus, DjView};
use gpui::{AppContext as _, Context, SharedString, Task};
use host::{Audio, Outlet, Output, Route};
use std::{sync::Arc, time::Duration};

const CHECK_EVERY: Duration = Duration::from_secs(2);

pub struct Outputs {
    audio: Arc<dyn Audio>,
    connected: Vec<Output>,
    wanted: Route,
    playing: Option<Route>,
    watch: Task<()>,
    /// The bus whose list of outputs is open.
    menu: Option<Bus>,
}

pub struct Choice {
    pub label: SharedString,
    pub outlet: Option<Outlet>,
    pub is_chosen: bool,
}

impl Outputs {
    pub fn new(audio: Arc<dyn Audio>, wanted: Route) -> Self {
        Self {
            audio,
            connected: Vec::new(),
            wanted,
            playing: None,
            watch: Task::ready(()),
            menu: None,
        }
    }

    pub fn menu(&self) -> Option<Bus> {
        self.menu
    }

    pub fn open_menu(&mut self, bus: Bus) {
        self.menu = Some(bus);
    }

    /// Returns whether one was open.
    pub fn close_menu(&mut self) -> bool {
        self.menu.take().is_some()
    }

    pub fn wanted(&self) -> &Route {
        &self.wanted
    }

    pub fn has_headphones(&self) -> bool {
        let playing = self.playing.as_ref();
        playing.is_some_and(|route| route.headphones.is_some())
    }

    /// The names of the outlets a bus could use now. The first leaves it to the system, or off.
    pub fn choices(&self, bus: Bus) -> Vec<Choice> {
        let available = self.wanted.available(&self.connected);
        let default = self.connected.iter().find(|output| output.is_default);
        let (chosen, unchosen) = match bus {
            Bus::Main => (
                available.main.as_ref(),
                default.map_or("System output".into(), |output| {
                    format!("System output ({})", output.name).into()
                }),
            ),
            Bus::Headphones => (available.headphones.as_ref(), "No headphones".into()),
        };
        // With only one place to play, the room has it.
        let offered = match (bus, self.connected.as_slice()) {
            (Bus::Headphones, [_]) => &[],
            (_, connected) => connected,
        };
        let first = Choice {
            label: unchosen,
            outlet: None,
            is_chosen: chosen.is_none(),
        };
        let rest = offered.iter().map(|output| Choice {
            label: output.name.clone().into(),
            outlet: Some(output.outlet.clone()),
            is_chosen: chosen == Some(&output.outlet),
        });
        std::iter::once(first).chain(rest).collect()
    }

    fn choose(&mut self, bus: Bus, outlet: Option<Outlet>) {
        match bus {
            Bus::Main => {
                self.wanted.main = outlet;
                if self.wanted.headphones == self.wanted.room(&self.connected) {
                    self.wanted.headphones = None;
                }
            }
            Bus::Headphones => {
                if outlet.is_some() {
                    self.settle_room(outlet.as_ref());
                }
                self.wanted.headphones = outlet;
            }
        }
    }

    /// Fixes where the room plays, away from the headphones. The system moves its own output to
    /// headphones as they connect, so following it would send them the room's sound.
    fn settle_room(&mut self, headphones: Option<&Outlet>) {
        let room = self.wanted.room(&self.connected);
        if room.as_ref() == headphones {
            let mut others = self.connected.iter().map(|output| &output.outlet);
            self.wanted.main = others.find(|outlet| Some(*outlet) != headphones).cloned();
        } else if self.wanted.main.is_none() {
            self.wanted.main = room;
        }
    }

    /// What a bus plays through now.
    pub fn current(&self, bus: Bus) -> SharedString {
        let route = self.wanted.available(&self.connected);
        let mut connected = self.connected.iter();
        let (output, none) = match bus {
            // Only the menu says if it is the system's choice, as there is little room for names.
            Bus::Main => (
                connected.find(|output| match &route.main {
                    Some(outlet) => output.outlet == *outlet,
                    None => output.is_default,
                }),
                "System output",
            ),
            Bus::Headphones => (
                connected.find(|output| Some(&output.outlet) == route.headphones.as_ref()),
                "No headphones",
            ),
        };
        output.map_or(none.into(), |output| output.name.clone().into())
    }
}

impl DjView {
    pub(crate) fn choose_output(
        &mut self,
        bus: Bus,
        outlet: Option<Outlet>,
        cx: &mut Context<Self>,
    ) {
        self.outputs.choose(bus, outlet);
        self.save_state(cx);
        self.watch_outputs(cx);
    }

    /// Plays through whatever is wanted and connected, from now on.
    pub(crate) fn watch_outputs(&mut self, cx: &mut Context<Self>) {
        let audio = self.outputs.audio.clone();
        self.outputs.watch = cx.spawn(async move |view, cx| {
            loop {
                let scan = audio.clone();
                let connected = cx.background_spawn(async move { scan.outputs() }).await;
                let changed = view.update(cx, |view, cx| match connected {
                    Ok(connected) => view.reroute(connected, cx),
                    Err(error) => {
                        view.report(error, cx);
                        None
                    }
                });
                let Ok(changed) = changed else { return };
                if let Some(route) = changed {
                    let (player, target) = (audio.clone(), route.clone());
                    let played = cx.background_spawn(async move { player.play(&target) });
                    let played = played.await;
                    let shown = view.update(cx, |view, cx| match played {
                        Ok(()) => {
                            view.outputs.playing = Some(route);
                            cx.notify();
                        }
                        Err(error) => view.report(error, cx),
                    });
                    if shown.is_err() {
                        return;
                    }
                }
                cx.background_executor().timer(CHECK_EVERY).await;
            }
        });
    }

    /// The route to change to, if what is connected calls for a change.
    fn reroute(&mut self, connected: Vec<Output>, cx: &mut Context<Self>) -> Option<Route> {
        let outputs = &mut self.outputs;
        if outputs.connected != connected {
            outputs.connected = connected;
            cx.notify();
        }
        let route = outputs.wanted.available(&outputs.connected);
        let working = outputs.audio.is_playing();
        if working && outputs.playing.as_ref() == Some(&route) {
            return None;
        }
        let lost = |before: Option<&Outlet>, wanted: &Option<Outlet>, now: &Option<Outlet>| {
            before.is_some() && before == wanted.as_ref() && now.is_none()
        };
        let before = outputs.playing.take().unwrap_or_default();
        let wanted = &outputs.wanted;
        let message = if lost(before.main.as_ref(), &wanted.main, &route.main) {
            Some("The main output was unplugged. Playing through the system output.")
        } else if lost(
            before.headphones.as_ref(),
            &wanted.headphones,
            &route.headphones,
        ) {
            let gone = |outlet: &Outlet| {
                outputs
                    .connected
                    .iter()
                    .all(|output| output.outlet != *outlet)
            };
            Some(match before.headphones.as_ref().is_some_and(gone) {
                true => "The headphones were unplugged.",
                false => "The system output moved to the headphones, so they now play the room.",
            })
        } else {
            None
        };
        if let Some(message) = message {
            self.report(anyhow::anyhow!(message), cx);
        }
        Some(route)
    }
}
