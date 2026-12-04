use super::LineControls;
use super::sys::InnerStream;
use crate::Purge;
use ::tokio::io::{AsyncRead, ReadBuf};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

crate::stream::define_half! {
    /// The read half of a split [`SerialStream`](super::SerialStream).
    ReadHalf
}

impl ReadHalf {
    /// Discards buffered data in that direction.
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner().purge(what)
    }
}

impl AsyncRead for ReadHalf {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.inner().poll_read(cx, buf)
    }
}
