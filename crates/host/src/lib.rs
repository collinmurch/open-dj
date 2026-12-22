//! Everything between the engine and the world: the link to an interface, and sound devices.

mod bridge;
mod link;
mod output;
mod speakers;

pub use bridge::{Drain, Feed, bridge};
pub use link::{Remote, Renderer, Unresponsive, link};
pub use output::{Audio, Outlet, Output, Route};
pub use speakers::Speakers;
