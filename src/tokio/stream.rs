use super::sys::InnerStream;
use super::{LineControls, ReadHalf, WriteHalf};
use crate::{AutoHalfDuplex, Direction, FullDuplex, HalfDuplex, Purge, SerialConfig};
use ::tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

/// An async serial port. See [`blocking::SerialStream`](crate::blocking::SerialStream)
/// for what the direction typestate `D` means.
///
/// If the adapter is unplugged, every call fails with
/// [`ErrorKind::NotConnected`](io::ErrorKind::NotConnected).
///
/// Dropping the stream closes the port on the runtime's next I/O poll, not
/// immediately. Opening the same port again straight away can fail with
/// [`ErrorKind::PermissionDenied`](io::ErrorKind::PermissionDenied); retry
/// after a short sleep.
#[allow(private_bounds)]
#[derive(Debug)]
pub struct SerialStream<D: Direction = FullDuplex> {
    controls: LineControls<D>,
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
    pub async fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner().flush_hardware().await
    }

    /// Settings, modem lines and breaks. Clone the result to use it from
    /// another thread or task while this stream reads or writes.
    pub fn line_controls(&self) -> &LineControls<D> {
        &self.controls
    }

    fn from_inner(inner: InnerStream) -> Self {
        Self {
            controls: LineControls::new(inner),
        }
    }

    fn inner(&self) -> &InnerStream {
        self.controls.inner()
    }

    fn into_direction<E: Direction>(self) -> SerialStream<E> {
        SerialStream {
            controls: self.controls.into_direction(),
        }
    }
}

crate::handle::impl_as_handle!(SerialStream<D>);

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

impl SerialStream<FullDuplex> {
    /// Splits the stream into halves that can move to different tasks.
    pub fn try_split(self) -> io::Result<(ReadHalf, WriteHalf)> {
        Ok((
            ReadHalf::new(self.controls.clone()),
            WriteHalf::new(self.controls),
        ))
    }
}

impl SerialStream<HalfDuplex> {
    /// Hands RTS control to the driver (RS-485 transmit enable).
    pub fn try_into_auto(self) -> io::Result<SerialStream<AutoHalfDuplex>> {
        self.controls.check_unique()?;
        crate::sys::enable_auto_rts(&self.inner().port())?;
        Ok(self.into_direction())
    }
}

impl TryFrom<SerialStream<HalfDuplex>> for SerialStream<AutoHalfDuplex> {
    type Error = io::Error;
    fn try_from(value: SerialStream<HalfDuplex>) -> Result<Self, Self::Error> {
        value.try_into_auto()
    }
}

impl SerialStream<AutoHalfDuplex> {
    /// Takes RTS control back from the driver. RTS starts low.
    pub fn try_into_manual(self) -> io::Result<SerialStream<HalfDuplex>> {
        self.controls.check_unique()?;
        crate::sys::disable_auto_rts(&self.inner().port())?;
        Ok(self.into_direction())
    }
}

impl TryFrom<SerialStream<AutoHalfDuplex>> for SerialStream<HalfDuplex> {
    type Error = io::Error;
    fn try_from(value: SerialStream<AutoHalfDuplex>) -> Result<Self, Self::Error> {
        value.try_into_manual()
    }
}
