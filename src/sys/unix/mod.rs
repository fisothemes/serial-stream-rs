//! Unix backend. Not written yet: `open` reports `Unsupported`, so no stream
//! exists and the line-control functions below can never be reached.

use crate::sys::{LineSettings, Setting};
use crate::{LineChange, ModemStatus};
use std::convert::Infallible;
use std::io;
use std::time::Duration;

/// The stub stream's port. It borrows an uninhabited value, so it can never
/// be made; the reference keeps the compiler from flagging callers as
/// unreachable code.
pub(crate) struct Port<'a>(pub(crate) &'a Infallible);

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

pub(crate) fn available_ports() -> io::Result<Vec<crate::PortInfo>> {
    Err(unsupported())
}

pub(crate) fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "serial-stream: the Unix backend is not implemented yet",
    )
}

pub(crate) fn line_settings(port: &Port<'_>) -> io::Result<LineSettings> {
    match *port.0 {}
}

pub(crate) fn set_line_setting(port: &Port<'_>, _: Setting) -> io::Result<()> {
    match *port.0 {}
}

pub(crate) fn set_dtr(port: &Port<'_>, _: bool) -> io::Result<()> {
    match *port.0 {}
}

pub(crate) fn set_rts(port: &Port<'_>, _: bool) -> io::Result<()> {
    match *port.0 {}
}

pub(crate) fn enable_auto_rts(port: &Port<'_>) -> io::Result<()> {
    match *port.0 {}
}

pub(crate) fn disable_auto_rts(port: &Port<'_>) -> io::Result<()> {
    match *port.0 {}
}

pub(crate) fn set_break(port: &Port<'_>, _: bool) -> io::Result<()> {
    match *port.0 {}
}

pub(crate) fn modem_status(port: &Port<'_>) -> io::Result<ModemStatus> {
    match *port.0 {}
}

pub(crate) fn wait_line_change(
    port: &Port<'_>,
    _: Option<Duration>,
    _: Option<&Cancel>,
) -> io::Result<LineChange> {
    match *port.0 {}
}
