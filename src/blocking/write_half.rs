use super::LineControls;
use super::sys::InnerStream;
use crate::Purge;
use std::io::{self, Write};
use std::time::Duration;

/// The write half of a split [`SerialStream`](super::SerialStream).
#[derive(Debug)]
pub struct WriteHalf {
    controls: LineControls,
}

impl WriteHalf {
    pub(super) fn new(controls: LineControls) -> Self {
        Self { controls }
    }

    /// Settings, modem lines and breaks, shared with the other half.
    pub fn line_controls(&self) -> &LineControls {
        &self.controls
    }

    fn inner(&self) -> &InnerStream {
        self.controls.inner()
    }

    /// Discards buffered data in that direction and aborts pending operations.
    /// See [`SerialStream::purge`](super::SerialStream::purge).
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner().purge(what)
    }

    /// Sets the write timeout. See
    /// [`SerialStream::set_write_timeout`](super::SerialStream::set_write_timeout).
    pub fn set_write_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner().set_write_timeout(timeout.into())
    }

    /// The current write timeout.
    pub fn write_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner().write_timeout())
    }

    /// Bytes written but not yet sent by the driver.
    pub fn bytes_to_write(&self) -> io::Result<usize> {
        self.inner().bytes_to_write()
    }

    /// Blocks until the driver has sent everything written so far.
    pub fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner().flush_hardware()
    }
}

crate::handle::impl_as_handle!(WriteHalf);

impl Write for WriteHalf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner().write(buf)
    }

    /// No user-space buffer; see [`flush_hardware`](WriteHalf::flush_hardware).
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
