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

/// Rejects what no port accepts, before the driver sees it, so every platform
/// fails the same way.
pub(crate) fn check_config<P: AsRef<str>, D: crate::config::Direction>(
    config: &crate::SerialConfig<P, D>,
) -> io::Result<()> {
    check_baud_rate(config.baud_rate())?;
    check_stop_bits(config.data_bits(), config.stop_bits())
}

/// A baud rate of 0 means "hang up" to Linux, which drops DTR.
pub(crate) fn check_baud_rate(baud_rate: BaudRate) -> io::Result<()> {
    if baud_rate.as_u32() == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the baud rate can't be 0",
        ));
    }
    Ok(())
}

/// 1.5 stop bits only exists with 5 data bits, and 2 stop bits doesn't: a UART
/// sends 1.5 when asked for 2 with 5 data bits.
pub(crate) fn check_stop_bits(data_bits: DataBits, stop_bits: StopBits) -> io::Result<()> {
    let reason = match (data_bits, stop_bits) {
        (DataBits::Five, StopBits::Two) => "5 data bits can't have 2 stop bits; use 1.5",
        (DataBits::Five, _) | (_, StopBits::One | StopBits::Two) => return Ok(()),
        (_, StopBits::OnePointFive) => "1.5 stop bits needs 5 data bits",
    };
    Err(io::Error::new(io::ErrorKind::InvalidInput, reason))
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
