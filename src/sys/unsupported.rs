//! Stand-in for systems without a backend yet (macOS and the BSDs so far).
//! `open` reports `Unsupported`, so no port exists and the methods below can
//! never be reached.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use crate::sys::{LineSettings, Setting};
use crate::{LineChange, ModemStatus};
use std::convert::Infallible;
use std::io;
use std::marker::PhantomData;
use std::os::fd::RawFd;
use std::time::Duration;

pub(crate) fn open<P: AsRef<str>, D: Direction>(
    config: &SerialConfig<P, D>,
) -> io::Result<Port<std::os::fd::OwnedFd>> {
    // Same order as the real backends, so a bad config fails the same way.
    crate::sys::check_config(config)?;
    Err(unsupported())
}

/// Uninhabited: no port can be opened, so every method is unreachable.
#[derive(Debug)]
pub(crate) struct Port<H>(Infallible, PhantomData<H>);

impl<H> Port<H> {
    #[cfg_attr(not(feature = "tokio"), allow(dead_code))]
    pub(crate) fn map_io<G>(self, _: impl FnOnce(H) -> io::Result<G>) -> io::Result<Port<G>> {
        match self.0 {}
    }

    #[cfg_attr(not(feature = "tokio"), allow(dead_code))]
    pub(crate) fn io(&self) -> &H {
        match self.0 {}
    }

    pub(crate) fn raw(&self) -> RawFd {
        match self.0 {}
    }

    pub(crate) fn handle(&self) -> std::os::fd::BorrowedFd<'_> {
        match self.0 {}
    }

    pub(crate) fn purge(&self, _: Purge) -> io::Result<()> {
        match self.0 {}
    }

    pub(crate) fn queue_lengths(&self) -> io::Result<(usize, usize)> {
        match self.0 {}
    }

    pub(crate) fn flush_hardware(&self) -> io::Result<()> {
        match self.0 {}
    }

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

#[cfg(target_os = "macos")]
pub(crate) use super::iokit::available_ports;

#[cfg(not(target_os = "macos"))]
pub(crate) fn available_ports() -> io::Result<Vec<crate::PortInfo>> {
    Err(unsupported())
}

pub(crate) fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "serial-stream doesn't support this operating system yet",
    )
}
