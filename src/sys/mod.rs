//! OS primitives shared by the blocking and tokio streams.
//!
//! Each platform module exposes the same set of free functions. The stream
//! types own the handle and decide how data moves; this layer only opens and
//! configures the port.

use std::io;
use std::time::Duration;

#[cfg(any(windows, test))]
mod device_id;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub(crate) use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

#[cfg_attr(not(windows), allow(dead_code))]
/// Rejects a zero timeout, the same way `std::net::TcpStream` does.
pub(crate) fn check_timeout(timeout: Option<Duration>) -> io::Result<()> {
    if timeout == Some(Duration::ZERO) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cannot set a 0 duration timeout",
        ));
    }
    Ok(())
}
