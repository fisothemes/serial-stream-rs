use super::sys::InnerStream;
use super::{LineControls, ReadHalf, WriteHalf};
use crate::{Direction, Purge, SerialConfig};
use ::tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

crate::stream::define_stream! {
    /// An async serial port. See [`blocking::SerialStream`](crate::blocking::SerialStream)
    /// for what the direction typestate `D` means.
    ///
    /// If the adapter is unplugged, every call fails with
    /// [`ErrorKind::NotConnected`](io::ErrorKind::NotConnected).
    ///
    /// Each `write` goes to the driver as one call. On Windows, a USB
    /// adapter's driver sends each call as its own USB transfer, which can
    /// take far longer than the bytes themselves. Collect small writes into
    /// one buffer, or wrap the stream in a [`BufWriter`](tokio::io::BufWriter),
    /// rather than writing a byte at a time.
    ///
    /// On Windows, dropping the stream closes the port on the runtime's next
    /// I/O poll, not immediately. Opening the same port again straight away can
    /// fail with [`ErrorKind::PermissionDenied`](io::ErrorKind::PermissionDenied);
    /// retry after a short sleep. On Linux and macOS the port closes at once.
}

#[allow(private_bounds)]
impl<D: Direction> SerialStream<D> {
    /// Opens and configures a port.
    ///
    /// Takes a [`SerialConfig`], a port name, or a `(name, BaudRate)` pair.
    ///
    /// # Panics
    ///
    /// Panics when called outside a tokio runtime with I/O enabled.
    pub fn open<P: AsRef<str>>(config: impl Into<SerialConfig<P, D>>) -> io::Result<Self> {
        Ok(Self::from_inner(InnerStream::open(&config.into())?))
    }

    /// Discards buffered data in that direction.
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner().purge(what)
    }

    /// Waits until the driver has sent everything written so far.
    ///
    /// Some USB adapters report this before the last bit has left the wire.
    /// On macOS, Apple's FTDI driver can report it late instead: after many
    /// small writes, this can take up to 30 s.
    pub async fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner().flush_hardware().await
    }
}

impl<D: Direction> AsyncRead for SerialStream<D> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.inner().poll_read(cx, buf)
    }
}

impl<D: Direction> AsyncWrite for SerialStream<D> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.inner().poll_write(cx, buf)
    }

    /// Waits until written data has reached the driver. Use
    /// [`flush_hardware`](SerialStream::flush_hardware) to wait for the UART.
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner().poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner().poll_flush(cx)
    }
}
