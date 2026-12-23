//! Async I/O on Windows.
//!
//! Tokio has no general wrapper for overlapped file handles, but its named
//! pipe type works on any overlapped handle, a COM port included (serial2-tokio
//! uses the same approach). The pipe is driven by mio, which keeps one read in
//! flight at all times and finishes writes in the background. The methods
//! below cover the three places where that differs from what a serial port
//! should do.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use crate::sys::{self, Port};
use ::tokio::io::ReadBuf;
use ::tokio::net::windows::named_pipe::NamedPipeClient;
use std::future::poll_fn;
use std::io;
use std::os::windows::io::{BorrowedHandle, IntoRawHandle, OwnedHandle};
use std::sync::Arc;
use std::task::{Context, Poll, ready};

/// The port, shared by a stream, its split halves and their `LineControls`.
/// Tokio's pipe owns the handle.
#[derive(Debug, Clone)]
pub(crate) struct InnerStream {
    port: Arc<Port<NamedPipeClient>>,
}

impl InnerStream {
    pub(crate) fn open<P: AsRef<str>, D: Direction>(
        config: &SerialConfig<P, D>,
    ) -> io::Result<Self> {
        // Reads return as soon as any byte arrives and never time out; async
        // callers use `tokio::time::timeout` instead.
        let port = sys::open(config, None, None)
            .map_err(|err| sys::with_port(config.port().as_str(), err))?
            .map_io(|handle: OwnedHandle| {
                // SAFETY: the handle is overlapped and owned; ownership moves to
                // tokio, which closes it on failure as well.
                unsafe { NamedPipeClient::from_raw_handle(handle.into_raw_handle()) }
            })?;
        Ok(Self {
            port: Arc::new(port),
        })
    }

    pub(crate) fn poll_read(
        &self,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        loop {
            ready!(self.port.io().poll_read_ready(cx))?;
            match self.port.io().try_read(buf.initialize_unfilled()) {
                // mio reports a zero-byte read as EOF, but on a serial port it
                // only means the 49.7-day read timeout expired. Keep waiting.
                Ok(0) => continue,
                Ok(n) => {
                    buf.advance(n);
                    return Poll::Ready(Ok(()));
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                // A purge aborted mio's background read. The caller didn't
                // start that read, so it isn't their error.
                Err(e) if sys::is_aborted(&e) => continue,
                Err(e) => return Poll::Ready(Err(sys::map_io_error(e))),
            }
        }
    }

    pub(crate) fn poll_write(&self, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        loop {
            ready!(self.port.io().poll_write_ready(cx))?;
            match self.port.io().try_write(buf) {
                Ok(n) => return Poll::Ready(Ok(n)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                // mio reports a purged background write on the next call. This
                // write hasn't started, so try it again.
                Err(e) if sys::is_aborted(&e) => continue,
                Err(e) => return Poll::Ready(Err(sys::map_io_error(e))),
            }
        }
    }

    /// Waits until mio's background write has reached the driver.
    ///
    /// mio copies every write into its own buffer and returns at once, and its
    /// own `flush` does nothing. An empty write only succeeds once no write is
    /// in flight, so that's what this waits for.
    ///
    /// This relies on mio marking the pipe writable again when its background
    /// write completes. Checked on hardware with mio 1.2.5; recheck the
    /// flush tests after a mio upgrade.
    pub(crate) fn poll_flush(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        loop {
            ready!(self.port.io().poll_write_ready(cx))?;
            match self.port.io().try_write(&[]) {
                Ok(_) => return Poll::Ready(Ok(())),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                // The pending write was purged, so nothing is left to flush.
                Err(e) if sys::is_aborted(&e) => return Poll::Ready(Ok(())),
                Err(e) => return Poll::Ready(Err(sys::map_io_error(e))),
            }
        }
    }

    pub(crate) async fn flush_hardware(&self) -> io::Result<()> {
        poll_fn(|cx| self.poll_flush(cx)).await?;
        // `FlushFileBuffers` blocks until the driver's transmit buffer is empty.
        let port = Arc::clone(&self.port);
        ::tokio::task::spawn_blocking(move || port.flush_hardware())
            .await
            .map_err(io::Error::other)?
    }

    pub(crate) fn port(&self) -> &Port<NamedPipeClient> {
        &self.port
    }

    pub(crate) fn handle(&self) -> BorrowedHandle<'_> {
        self.port.handle()
    }

    /// Whether this is the only copy, so no stream, half or `LineControls`
    /// shares the port.
    pub(crate) fn is_unique(&self) -> bool {
        Arc::strong_count(&self.port) == 1
    }

    pub(crate) fn purge(&self, what: Purge) -> io::Result<()> {
        self.port.purge(what)?;
        if matches!(what, Purge::Read | Purge::Both) {
            self.discard_read_ahead();
        }
        Ok(())
    }

    /// `PurgeComm` can't reach bytes mio has already read into its own
    /// buffer, so read and drop them here.
    fn discard_read_ahead(&self) {
        let mut scratch = [0u8; 256];
        while let Ok(n) = self.port.io().try_read(&mut scratch) {
            if n == 0 {
                break;
            }
        }
    }
}
