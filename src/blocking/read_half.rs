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

    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner.purge(what)
    }

    pub fn set_read_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner.set_read_timeout(timeout.into())
    }

    pub fn read_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner.read_timeout())
    }
}

impl Read for ReadHalf {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}
