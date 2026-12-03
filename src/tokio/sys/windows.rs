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
use crate::sys;
use ::tokio::io::ReadBuf;
use ::tokio::net::windows::named_pipe::NamedPipeClient;
use std::future::poll_fn;
use std::io;
use std::os::windows::io::{AsHandle, BorrowedHandle, IntoRawHandle};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, ready};

/// The port, shared by a stream and its split halves.
#[derive(Debug, Clone)]
pub(crate) struct InnerStream {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    pipe: NamedPipeClient,
    /// Held for the length of a line-change wait. Windows allows one pending
    /// wait per port, so a second wait queues here instead of failing.
    line_wait: Mutex<()>,
}

impl InnerStream {
    pub(crate) fn open<P: AsRef<str>, D: Direction>(
        config: &SerialConfig<P, D>,
    ) -> io::Result<Self> {
        // Reads return as soon as any byte arrives and never time out; async
        // callers use `tokio::time::timeout` instead.
        let handle = sys::open(config, sys::comm_timeouts(None, None))?;
        // SAFETY: the handle is overlapped and owned; ownership moves to tokio,
        // which closes it on failure as well.
        let pipe = unsafe { NamedPipeClient::from_raw_handle(handle.into_raw_handle())? };
        Ok(Self {
            shared: Arc::new(Shared {
                pipe,
                line_wait: Mutex::new(()),
            }),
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
            ready!(self.shared.pipe.poll_read_ready(cx))?;
            match self.shared.pipe.try_read(buf.initialize_unfilled()) {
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
            ready!(self.shared.pipe.poll_write_ready(cx))?;
            match self.shared.pipe.try_write(buf) {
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
    pub(crate) fn poll_flush(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        loop {
            ready!(self.shared.pipe.poll_write_ready(cx))?;
            match self.shared.pipe.try_write(&[]) {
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
        let shared = Arc::clone(&self.shared);
        ::tokio::task::spawn_blocking(move || sys::flush_hardware(&shared.pipe))
            .await
            .map_err(io::Error::other)?
    }

    pub(crate) fn port(&self) -> BorrowedHandle<'_> {
        self.shared.pipe.as_handle()
    }

    /// Whether this is the only copy, so no stream, half or `LineControls`
    /// shares the port.
    pub(crate) fn is_unique(&self) -> bool {
        Arc::strong_count(&self.shared) == 1
    }

    pub(crate) fn lock_line_wait(&self) -> MutexGuard<'_, ()> {
        self.shared
            .line_wait
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn purge(&self, what: Purge) -> io::Result<()> {
        sys::purge(&self.shared.pipe, what)?;
        if matches!(what, Purge::Read | Purge::Both) {
            self.discard_read_ahead();
        }
        Ok(())
    }

    /// `PurgeComm` can't reach bytes mio has already read into its own
    /// buffer, so read and drop them here.
    fn discard_read_ahead(&self) {
        let mut scratch = [0u8; 256];
        while let Ok(n) = self.shared.pipe.try_read(&mut scratch) {
            if n == 0 {
                break;
            }
        }
    }
}
