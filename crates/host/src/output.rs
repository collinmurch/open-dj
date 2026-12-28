use serde::{Deserialize, Serialize};

/// A stereo pair of channels on a connected device.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Outlet {
    /// The system's persistent ID, not the display name.
    pub device: String,
    pub pair: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub outlet: Outlet,
    pub name: String,
    /// The system's default output.
    pub is_default: bool,
}

/// Where each bus plays.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    /// `None` follows the system default as it changes.
    pub main: Option<Outlet>,
    pub headphones: Option<Outlet>,
}

impl Route {
    /// The part of this route that is connected. Headphones never share the main outlet, which
    /// would play the track being prepared to the room.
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

    /// Where the main bus actually plays.
    pub fn room(&self, outputs: &[Output]) -> Option<Outlet> {
        let chosen = |output: &&Output| Some(&output.outlet) == self.main.as_ref();
        let mut outputs = outputs.iter();
        let room = outputs.clone().find(chosen);
        room.or_else(|| outputs.find(|output| output.is_default))
            .map(|output| output.outlet.clone())
    }
}

/// This machine's sound devices, or fake ones. Calls may be slow, so make them in the background.
pub trait Audio: Send + Sync {
    fn outputs(&self) -> anyhow::Result<Vec<Output>>;

    /// Plays through `route` until told otherwise, without interrupting the mix.
    fn play(&self, route: &Route) -> anyhow::Result<()>;

    /// False once a device has failed and `play` is needed again.
    fn is_playing(&self) -> bool;
}
