use serde::{Deserialize, Serialize};

/// A stereo pair of channels on a connected device.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Outlet {
    /// The system's lasting name for the device, not its display name.
    pub device: String,
    pub pair: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub outlet: Outlet,
    pub name: String,
    /// Where the system sends sound when nothing is chosen.
    pub is_default: bool,
}

/// Where each bus plays.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    /// `None` follows the system's default, even as it changes.
    pub main: Option<Outlet>,
    pub headphones: Option<Outlet>,
}

impl Route {
    /// As much of this route as is connected. Headphones never share the main outlet, which would
    /// play the track being prepared to the room.
    pub fn available(&self, outputs: &[Output]) -> Self {
        let connected = |outlet: &&Outlet| outputs.iter().any(|output| output.outlet == **outlet);
        let main = self.main.as_ref().filter(connected).cloned();
        let room = self.room(outputs);
        let headphones = self
            .headphones
            .as_ref()
            .filter(connected)
            .filter(|outlet| Some(*outlet) != room.as_ref())
            .cloned();
        Self { main, headphones }
    }

    /// Where the main bus really plays.
    pub fn room(&self, outputs: &[Output]) -> Option<Outlet> {
        let chosen = |output: &&Output| Some(&output.outlet) == self.main.as_ref();
        let mut outputs = outputs.iter();
        let room = outputs.clone().find(chosen);
        room.or_else(|| outputs.find(|output| output.is_default))
            .map(|output| output.outlet.clone())
    }
}

/// The sound devices of this machine, or of a pretend one. Calls may be slow, so make them away
/// from the interface.
pub trait Audio: Send + Sync {
    fn outputs(&self) -> anyhow::Result<Vec<Output>>;

    /// Plays through `route` until told otherwise. The mix carries on through a change.
    fn play(&self, route: &Route) -> anyhow::Result<()>;

    /// False once a device has failed and `play` is needed again.
    fn is_playing(&self) -> bool;
}
