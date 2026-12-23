//! Async I/O on Unix: the non-blocking descriptor, registered with tokio's
//! reactor through `AsyncFd`.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use crate::sys::{self, Device, Port};
use ::tokio::io::ReadBuf;
use ::tokio::io::unix::AsyncFd;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::sync::Arc;
use std::task::{Context, Poll, ready};

/// The port, shared by a stream, its split halves and their `LineControls`.
#[derive(Debug, Clone)]
pub(crate) struct InnerStream {
    port: Arc<Port<AsyncFd<Device>>>,
}

impl InnerStream {
    pub(crate) fn open<P: AsRef<str>, D: Direction>(
        config: &SerialConfig<P, D>,
    ) -> io::Result<Self> {
        let port = sys::open(config)
            .map_err(|err| sys::with_port(config.port().as_str(), err))?
            .map_io(|fd| {
                // SAFETY: the `Device` keeps the same descriptor open until the
                // `AsyncFd` drops it.
                unsafe { AsyncFd::register(fd) }.map_err(io::Error::from)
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
            let mut ready = ready!(self.port.io().poll_read_ready(cx))?;
            let unfilled = buf.initialize_unfilled();
            let result = ready.try_io(|fd| {
                // SAFETY: the descriptor is open and `unfilled` is valid for its length.
                let n = unsafe {
                    libc::read(fd.as_raw_fd(), unfilled.as_mut_ptr().cast(), unfilled.len())
                };
                result_of(n)
            });
            match result {
                // Readable with nothing to read: the device hung up.
                Ok(Ok(0)) => return Poll::Ready(Err(sys::not_connected())),
                Ok(Ok(n)) => {
                    buf.advance(n);
                    return Poll::Ready(Ok(()));
                }
                Ok(Err(err)) if err.kind() == io::ErrorKind::Interrupted => continue,
                Ok(Err(err)) => return Poll::Ready(Err(sys::map_io_error(err))),
                // Not ready after all; `try_io` cleared the readiness.
                Err(_would_block) => continue,
            }
        }
    }

    pub(crate) fn poll_write(&self, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        loop {
            let mut ready = ready!(self.port.io().poll_write_ready(cx))?;
            let result = ready.try_io(|fd| {
                // SAFETY: the descriptor is open and `buf` is valid for its length.
                let n = unsafe { libc::write(fd.as_raw_fd(), buf.as_ptr().cast(), buf.len()) };
                result_of(n)
            });
            match result {
                Ok(Ok(n)) => return Poll::Ready(Ok(n)),
                Ok(Err(err)) if err.kind() == io::ErrorKind::Interrupted => continue,
                Ok(Err(err)) => return Poll::Ready(Err(sys::map_io_error(err))),
                Err(_would_block) => continue,
            }
        }
    }

    /// Writes go straight to the driver, so there is nothing to flush here.
    #[allow(clippy::unused_self)]
    pub(crate) fn poll_flush(&self, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    /// Waits on tokio's blocking pool, as `tcdrain` blocks the thread.
    pub(crate) async fn flush_hardware(&self) -> io::Result<()> {
        let port = Arc::clone(&self.port);
        ::tokio::task::spawn_blocking(move || port.flush_hardware())
            .await
            .map_err(io::Error::other)?
    }

    pub(crate) fn port(&self) -> &Port<AsyncFd<Device>> {
        &self.port
    }

    pub(crate) fn handle(&self) -> BorrowedFd<'_> {
        self.port.handle()
    }

    /// Whether this is the only copy, so no stream, half or `LineControls`
    /// shares the port.
    pub(crate) fn is_unique(&self) -> bool {
        Arc::strong_count(&self.port) == 1
    }

    pub(crate) fn purge(&self, what: Purge) -> io::Result<()> {
        self.port.purge(what)
    }
}

/// The result of a `read` or `write` call, with `-1` as the OS error.
fn result_of(n: isize) -> io::Result<usize> {
    if n < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(n as usize)
    }
}
