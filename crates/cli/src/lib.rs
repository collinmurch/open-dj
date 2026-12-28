//! Drives the real interface and engine without a window, a GPU or a sound card.

mod bench;
mod compare;
mod desk;
pub mod e2e;
mod expect;
mod facts;
mod film;
mod fixture;
mod fuzz;
mod raster;
pub mod reach;
mod script;
mod session;
mod stage;

pub use bench::bench;
pub use compare::compare;
pub use fuzz::fuzz;
pub use script::{Aim, Script, run_all};
pub use session::Session;
