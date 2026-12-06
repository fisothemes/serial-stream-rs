//! Unix backend. Only port listing on Linux is written so far: `open`
//! reports `Unsupported`, so no stream exists and the line-control functions
//! below can never be reached.

use crate::sys::{LineSettings, Setting};
use crate::{LineChange, ModemStatus};
use std::convert::Infallible;
use std::io;
use std::time::Duration;

#[cfg(target_os = "linux")]
mod sysfs;

/// The stub stream's port. Uninhabited: no stream can be opened, so no port
/// exists, and every method below is unreachable.
pub(crate) struct Port(Infallible);

impl Port {
    pub(crate) fn line_settings(&self) -> io::Result<LineSettings> {
        match self.0 {}
    }

    pub(crate) fn set_line_setting(&self, _: Setting) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn set_dtr(&self, _: bool) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn set_rts(&self, _: bool) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn enable_auto_rts(&self) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn disable_auto_rts(&self) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn set_break(&self, _: bool) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn modem_status(&self) -> io::Result<ModemStatus> {
        match self.0 {}
    }

    pub(crate) fn wait_line_change(
        &self,
        _: Option<Duration>,
        _: Option<&Cancel>,
    ) -> io::Result<LineChange> {
        match self.0 {}
    }
}

/// Stands in for the Windows cancel signal; with no stream, nothing waits on it.
pub(crate) struct Cancel;

// Only the tokio stream cancels waits.
#[cfg_attr(not(feature = "tokio"), allow(dead_code))]
impl Cancel {
    pub(crate) fn new() -> io::Result<Self> {
        Ok(Self)
    }

    pub(crate) fn signal(&self) {}
}

#[cfg(target_os = "linux")]
pub(crate) use sysfs::available_ports;

#[cfg(not(target_os = "linux"))]
pub(crate) fn available_ports() -> io::Result<Vec<crate::PortInfo>> {
    Err(unsupported())
}

pub(crate) fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "serial-stream: the Unix backend is not implemented yet",
    )
}
