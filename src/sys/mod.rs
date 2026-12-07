//! OS primitives shared by the blocking and tokio streams.
//!
//! Each platform module exposes the same set of free functions. The stream
//! types own the handle and decide how data moves; this layer only opens and
//! configures the port.

use crate::{BaudRate, DataBits, FlowControl, Parity, StopBits};
use std::io;
use std::time::Duration;

#[cfg(any(windows, test))]
mod device_id;

#[cfg(unix)]
mod errno;
#[cfg(unix)]
pub(crate) use errno::*;

#[cfg(target_os = "linux")]
mod unix;
#[cfg(target_os = "linux")]
pub(crate) use unix::*;

#[cfg(all(unix, not(target_os = "linux")))]
mod unsupported;
#[cfg(all(unix, not(target_os = "linux")))]
pub(crate) use unsupported::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

/// The line settings as the driver currently has them.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))] // only where no backend exists
#[derive(Debug, Clone, Copy)]
pub(crate) struct LineSettings {
    pub(crate) baud_rate: BaudRate,
    pub(crate) data_bits: DataBits,
    pub(crate) parity: Parity,
    pub(crate) stop_bits: StopBits,
    pub(crate) flow_control: FlowControl,
}

/// One line setting to change on an open port.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))] // only where no backend exists
#[derive(Debug, Clone, Copy)]
pub(crate) enum Setting {
    BaudRate(BaudRate),
    DataBits(DataBits),
    Parity(Parity),
    StopBits(StopBits),
    FlowControl(FlowControl),
}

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
