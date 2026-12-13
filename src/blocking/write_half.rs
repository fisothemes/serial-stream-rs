use super::LineControls;
use super::sys::InnerStream;
use crate::Purge;
use std::io::{self, Write};
use std::time::Duration;

crate::stream::define_half! {
    /// The write half of a split [`SerialStream`](super::SerialStream).
    WriteHalf
}

impl WriteHalf {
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
    ///
    /// Through a `BufWriter`, call `flush()` first so the buffered bytes reach
    /// the driver, then `get_mut().flush_hardware()`.
    pub fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner().flush_hardware()
    }
}

impl Write for WriteHalf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner().write(buf)
    }

    /// No user-space buffer; see [`flush_hardware`](WriteHalf::flush_hardware).
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
