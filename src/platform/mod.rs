//! What each operating system does its own way. Places are in the units the
//! desktop itself uses: points on macOS, pixels on Windows and Linux.

/// What the mouse and the system are up to, besides where the pointer is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signals {
    /// Left, right, middle.
    pub buttons: [bool; 3],
    /// Signed scroll wheel delta in web-like pixels since the last read:
    /// positive scrolls down the page (forward roll), negative scrolls up (backward roll).
    pub scroll: f32,
    pub loading: bool,
    pub volume: Option<cat_cursor::volume::Volume>,
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
compile_error!("the cat lives on Windows, macOS, and Linux only");
