//! Placeholder until the async Unix backend exists. `open` always fails, so
//! the other methods can never be reached.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use ::tokio::io::ReadBuf;
use std::convert::Infallible;
use std::io;
use std::task::{Context, Poll};

#[derive(Debug, Clone)]
pub(crate) struct InnerStream(Infallible);

#[allow(clippy::unused_self, clippy::unused_async)]
impl InnerStream {
    pub(crate) fn port(&self) -> &crate::sys::Port<std::os::fd::OwnedFd> {
        match self.0 {}
    }

    pub(crate) fn is_unique(&self) -> bool {
        match self.0 {}
    }

    pub(crate) fn open<P: AsRef<str>, D: Direction>(_: &SerialConfig<P, D>) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the tokio stream is not supported on this operating system yet",
        ))
    }

    pub(crate) fn poll_read(
        &self,
        _: &mut Context<'_>,
        _: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.0 {}
    }
    pub(crate) fn poll_write(&self, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
        match self.0 {}
    }
    pub(crate) fn poll_flush(&self, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.0 {}
    }
    pub(crate) async fn flush_hardware(&self) -> io::Result<()> {
        match self.0 {}
    }
    pub(crate) fn purge(&self, _: Purge) -> io::Result<()> {
        match self.0 {}
    }
}
