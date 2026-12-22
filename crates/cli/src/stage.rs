use anyhow::ensure;
use host::{Audio, Outlet, Output, Route};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Pretend sound devices that a script can plug in and pull out.
#[derive(Default)]
pub struct Stage {
    connected: Mutex<Vec<Output>>,
    route: Mutex<Option<Route>>,
}

impl Stage {
    /// The first device plugged in is the system's default.
    pub fn plug(&self, name: &str, channels: u16) {
        let mut connected = lock(&self.connected);
        let is_first = connected.is_empty();
        let pairs = (channels / 2).max(1);
        connected.extend((0..pairs).map(|pair| Output {
            outlet: Outlet {
                device: name.to_owned(),
                pair,
            },
            name: match pairs {
                1 => name.to_owned(),
                _ => format!("{name} {}/{}", pair * 2 + 1, pair * 2 + 2),
            },
            is_default: is_first && pair == 0,
        }));
    }

    pub fn unplug(&self, name: &str) -> anyhow::Result<()> {
        let mut connected = lock(&self.connected);
        let before = connected.len();
        connected.retain(|output| output.outlet.device != name);
        ensure!(connected.len() < before, "{name} is not plugged in");
        if let Some(first) = connected.first_mut() {
            first.is_default = true;
        }
        Ok(())
    }

    pub fn has_headphones(&self) -> bool {
        let route = lock(&self.route);
        route
            .as_ref()
            .is_some_and(|route| route.headphones.is_some())
    }
}

impl Audio for Stage {
    fn outputs(&self) -> anyhow::Result<Vec<Output>> {
        Ok(lock(&self.connected).clone())
    }

    fn play(&self, route: &Route) -> anyhow::Result<()> {
        ensure!(
            route.available(&lock(&self.connected)) == *route,
            "asked to play through something that is not connected"
        );
        *lock(&self.route) = Some(route.clone());
        Ok(())
    }

    fn is_playing(&self) -> bool {
        let connected = lock(&self.connected);
        let route = lock(&self.route);
        route
            .as_ref()
            .is_some_and(|route| route.available(&connected) == *route)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
