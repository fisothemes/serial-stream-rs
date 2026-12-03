use super::LineControls;
use super::sys::InnerStream;
use crate::Purge;
use ::tokio::io::AsyncWrite;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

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

    /// Discards buffered data in that direction.
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner().purge(what)
    }

    /// Waits until the driver has sent everything written so far.
    pub async fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner().flush_hardware().await
    }
}

crate::handle::impl_as_handle!(WriteHalf);

impl AsyncWrite for WriteHalf {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.inner().poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner().poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner().poll_flush(cx)
    }
}
