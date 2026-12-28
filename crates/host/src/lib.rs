//! Connects the engine to an interface and to sound devices.

mod bridge;
mod link;
mod output;
mod speakers;

pub use bridge::{Drain, Feed, bridge};
pub use link::{Remote, Renderer, Unresponsive, link};
pub use output::{Audio, Outlet, Output, Route};
pub use speakers::Speakers;
