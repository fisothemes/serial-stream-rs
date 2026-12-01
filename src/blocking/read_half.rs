use super::sys::InnerStream;
use crate::Purge;
use std::io::{self, Read};
use std::time::Duration;

/// The read half of a split [`SerialStream`](super::SerialStream).
#[derive(Debug)]
pub struct ReadHalf {
    inner: InnerStream,
}

impl ReadHalf {
    pub(super) fn new(inner: InnerStream) -> Self {
        Self { inner }
    }

    /// Discards buffered data in that direction and aborts pending operations.
    /// See [`SerialStream::purge`](super::SerialStream::purge).
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner.purge(what)
    }

    /// Sets the read timeout. See
    /// [`SerialStream::set_read_timeout`](super::SerialStream::set_read_timeout).
    pub fn set_read_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner.set_read_timeout(timeout.into())
    }

    /// The current read timeout.
    pub fn read_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner.read_timeout())
    }

    /// Bytes received by the driver and not yet read.
    pub fn bytes_to_read(&self) -> io::Result<usize> {
        self.inner.bytes_to_read()
    }
}

crate::handle::impl_as_handle!(ReadHalf);

impl Read for ReadHalf {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}
