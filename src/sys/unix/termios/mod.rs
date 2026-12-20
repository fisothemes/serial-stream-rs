//! Reading and writing line settings. Linux uses `termios2`, which takes any
//! baud rate as a number; macOS uses the standard calls plus Apple's own
//! speed call. Both offer the same functions.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::*;

#[cfg(target_os = "macos")]
mod apple;
#[cfg(target_os = "macos")]
pub(crate) use apple::*;
