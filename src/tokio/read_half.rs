use super::LineControls;
use super::sys::InnerStream;
use crate::Purge;
use ::tokio::io::{AsyncRead, ReadBuf};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

/// The read half of a split [`SerialStream`](super::SerialStream).
#[derive(Debug)]
pub struct ReadHalf {
    controls: LineControls,
}

impl ReadHalf {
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

    /// Discards buffered data in that direction.
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner().purge(what)
    }
}

crate::handle::impl_as_handle!(ReadHalf);

impl AsyncRead for ReadHalf {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.inner().poll_read(cx, buf)
    }
}
