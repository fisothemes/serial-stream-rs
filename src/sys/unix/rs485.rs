//! RS-485 mode through the driver (`TIOCSRS485`): the UART drives RTS around
//! each send, with optional delays, so a transceiver's driver-enable pin can
//! follow it.
//!
//! Only drivers for UARTs with RS-485 support offer it, mostly on embedded
//! boards. USB adapters with RS-485 transceivers usually switch direction in
//! their own hardware and don't need it.

use crate::AutoHalfDuplex;
#[cfg(target_os = "linux")]
use crate::sys::check;
use std::io;
use std::os::fd::RawFd;
#[cfg(target_os = "linux")]
use std::time::Duration;

// Flags from `<linux/serial.h>`. `libc` doesn't define them.
#[cfg(target_os = "linux")]
const ENABLED: u32 = 1 << 0;
#[cfg(target_os = "linux")]
const RTS_ON_SEND: u32 = 1 << 1;
#[cfg(target_os = "linux")]
const RTS_AFTER_SEND: u32 = 1 << 2;
#[cfg(target_os = "linux")]
const TERMINATE_BUS: u32 = 1 << 5;

/// `struct serial_rs485` from `<linux/serial.h>`. `libc` doesn't define it.
#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Debug, Default)]
struct SerialRs485 {
    flags: u32,
    delay_rts_before_send: u32,
    delay_rts_after_send: u32,
    padding: [u32; 5],
}

/// macOS drivers have no RS-485 mode.
#[cfg(target_os = "macos")]
pub(crate) fn enable(_: RawFd, _: &AutoHalfDuplex) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "macOS has no RS-485 mode",
    ))
}

#[cfg(target_os = "macos")]
pub(crate) fn disable(_: RawFd) -> io::Result<()> {
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) fn enable(fd: RawFd, settings: &AutoHalfDuplex) -> io::Result<()> {
    // RTS is asserted while sending, and released after, unless inverted.
    let (on_send, after_send) = if settings.invert_rts() {
        (0, RTS_AFTER_SEND)
    } else {
        (RTS_ON_SEND, 0)
    };
    let mut flags = ENABLED | on_send | after_send;
    if settings.terminate_bus() {
        flags |= TERMINATE_BUS;
    }
    set(
        fd,
        &SerialRs485 {
            flags,
            delay_rts_before_send: millis(settings.delay_before_send()),
            delay_rts_after_send: millis(settings.delay_after_send()),
            ..SerialRs485::default()
        },
    )
}

#[cfg(target_os = "linux")]
pub(crate) fn disable(fd: RawFd) -> io::Result<()> {
    set(fd, &SerialRs485::default())
}

#[cfg(target_os = "linux")]
fn set(fd: RawFd, config: &SerialRs485) -> io::Result<()> {
    // SAFETY: `fd` is open and `config` matches the kernel's struct.
    match check(unsafe { libc::ioctl(fd, libc::TIOCSRS485, config) }) {
        Err(err)
            if matches!(
                err.raw_os_error(),
                Some(libc::ENOTTY | libc::EINVAL | libc::EOPNOTSUPP)
            ) =>
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "this port's driver has no RS-485 mode",
            ))
        }
        result => result.map(drop),
    }
}

/// The driver takes delays in whole milliseconds; round up so a delay is never
/// shorter than asked.
#[cfg(target_os = "linux")]
fn millis(duration: Duration) -> u32 {
    let ms = duration.as_nanos().div_ceil(1_000_000);
    ms.min(u128::from(u32::MAX)) as u32
}
