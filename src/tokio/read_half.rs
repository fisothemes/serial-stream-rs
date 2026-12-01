use super::sys::InnerStream;
use crate::Purge;
use ::tokio::io::{AsyncRead, ReadBuf};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

/// The read half of a split [`SerialStream`](super::SerialStream).
#[derive(Debug)]
pub struct ReadHalf {
    inner: InnerStream,
}

impl ReadHalf {
    pub(super) fn new(inner: InnerStream) -> Self {
        Self { inner }
    }

    /// Discards buffered data in that direction.
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner.purge(what)
    }
}

crate::handle::impl_as_handle!(ReadHalf);

impl AsyncRead for ReadHalf {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.inner.poll_read(cx, buf)
    }
}
