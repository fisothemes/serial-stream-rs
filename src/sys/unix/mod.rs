//! Linux and macOS backend.
//!
//! Most of it is plain POSIX. The differences: settings (`termios2` on Linux,
//! Apple's speed call on macOS), port listing (sysfs on Linux, IOKit on
//! macOS), and line-change counters and RS-485 mode, which only Linux has.

mod icount;
mod port;
mod rs485;
#[cfg(target_os = "linux")]
mod sysfs;
mod termios;

#[cfg(target_os = "macos")]
pub(crate) use crate::sys::iokit::available_ports;
#[cfg(feature = "tokio")]
pub(crate) use port::Cancel;
pub(crate) use port::{Device, Port, open};
#[cfg(target_os = "linux")]
pub(crate) use sysfs::available_ports;
