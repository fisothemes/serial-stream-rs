//! Linux backend.
//!
//! Most of it is plain POSIX that macOS and the BSDs share; `termios2` (any
//! baud rate) and sysfs (port listing) are Linux-only.

mod icount;
mod port;
mod rs485;
mod sysfs;
mod termios;

#[cfg(feature = "tokio")]
pub(crate) use port::Cancel;
pub(crate) use port::{Port, open};
pub(crate) use sysfs::available_ports;
