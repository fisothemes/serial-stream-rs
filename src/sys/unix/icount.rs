//! The driver's line-event counters (`TIOCGICOUNT`). Linux only; on macOS
//! `read` always fails and line waits compare levels alone.
//!
//! Each UART driver counts the changes it sees on CTS, DSR, RI and CD, and the
//! breaks it receives. Comparing two readings shows whether anything happened
//! in between, even if a line went up and back down.

use std::io;
use std::os::fd::RawFd;

/// `struct serial_icounter_struct` from `<linux/serial.h>`. `libc` doesn't
/// define it.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) struct Counters {
    cts: libc::c_int,
    dsr: libc::c_int,
    rng: libc::c_int,
    dcd: libc::c_int,
    rx: libc::c_int,
    tx: libc::c_int,
    frame: libc::c_int,
    overrun: libc::c_int,
    parity: libc::c_int,
    brk: libc::c_int,
    buf_overrun: libc::c_int,
    reserved: [libc::c_int; 9],
}

impl Counters {
    /// Fails on drivers that keep no counts, such as pseudo-terminals, and
    /// always on macOS, which has no such counters.
    #[cfg(target_os = "macos")]
    pub(crate) fn read(_: RawFd) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Fails on drivers that keep no counts, such as pseudo-terminals.
    #[cfg(target_os = "linux")]
    pub(crate) fn read(fd: RawFd) -> io::Result<Self> {
        let mut counters = Self::default();
        // SAFETY: `fd` is open and `counters` matches the kernel's struct.
        crate::sys::check(unsafe { libc::ioctl(fd, libc::TIOCGICOUNT, &mut counters) })?;
        Ok(counters)
    }

    /// Whether a modem line changed or a break arrived since `earlier`.
    pub(crate) fn changed_since(&self, earlier: &Self) -> bool {
        self.cts != earlier.cts
            || self.dsr != earlier.dsr
            || self.rng != earlier.rng
            || self.dcd != earlier.dcd
            || self.break_since(earlier)
    }

    pub(crate) fn break_since(&self, earlier: &Self) -> bool {
        self.brk != earlier.brk
    }
}
