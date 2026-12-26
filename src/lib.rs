//! The parts of the cat that know nothing about the operating system.

pub mod cat;
pub mod figure;
pub mod pet;
pub mod pose;
#[cfg(feature = "desktop")]
pub mod preview;
#[cfg(feature = "desktop")]
pub mod render;
pub mod signals;
pub mod sprite;
pub mod volume;
