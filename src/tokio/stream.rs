use super::sys::InnerStream;
use super::{ReadHalf, WriteHalf};
use crate::{AutoHalfDuplex, Direction, FullDuplex, HalfDuplex, Port, Purge, SerialConfig};
use ::tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use std::io;
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll};

/// An async serial port. See [`blocking::SerialStream`](crate::blocking::SerialStream)
/// for what the direction typestate `D` means.
///
/// Dropping the stream closes the port on the runtime's next I/O poll, not
/// immediately. Opening the same port again straight away can fail with
/// [`ErrorKind::PermissionDenied`](io::ErrorKind::PermissionDenied); retry
/// after a short sleep.
#[allow(private_bounds)]
#[derive(Debug)]
pub struct SerialStream<D: Direction = FullDuplex> {
    inner: InnerStream,
    _direction: PhantomData<D>,
}

#[allow(private_bounds)]
impl<D: Direction> SerialStream<D> {
    /// Opens and configures a port.
    ///
    /// Takes a [`SerialConfig`], a port name, or a `(name, BaudRate)` pair.
    /// The config's read and write timeouts are ignored; use `tokio::time::timeout`.
    ///
    /// # Panics
    ///
    /// Panics when called outside a tokio runtime with I/O enabled.
    pub fn open<P: AsRef<str>>(config: impl Into<SerialConfig<P, D>>) -> io::Result<Self> {
        Ok(Self::from_inner(InnerStream::open(&config.into())?))
    }

    /// Discards buffered data in that direction.
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner.purge(what)
    }

    /// Waits until the driver has sent everything written so far.
    ///
    /// Some USB adapters report this before the last bit has left the wire.
    pub async fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner.flush_hardware().await
    }

    fn from_inner(inner: InnerStream) -> Self {
        Self {
            inner,
            _direction: PhantomData,
        }
    }

    fn into_direction<E: Direction>(self) -> SerialStream<E> {
        SerialStream::from_inner(self.inner)
    }
}

crate::handle::impl_as_handle!(SerialStream<D>);

impl<D: Direction> AsyncRead for SerialStream<D> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.inner.poll_read(cx, buf)
    }
}

impl<D: Direction> AsyncWrite for SerialStream<D> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.inner.poll_write(cx, buf)
    }

    /// Waits until written data has reached the driver. Use
    /// [`flush_hardware`](SerialStream::flush_hardware) to wait for the UART.
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner.poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner.poll_flush(cx)
    }
}

impl SerialStream {
    /// Lists the serial ports the OS currently knows about.
    ///
    /// The element type is up to you: `Port<String>` is the usual choice.
    pub fn available_ports<P: AsRef<str> + From<String>>()
    -> io::Result<impl Iterator<Item = Port<P>>> {
        let ports = crate::sys::available_ports()?;
        Ok(ports.into_iter().map(|name| Port::new(P::from(name))))
    }
}

impl SerialStream<FullDuplex> {
    /// Splits the stream into halves that can move to different tasks.
    pub fn try_split(self) -> io::Result<(ReadHalf, WriteHalf)> {
        Ok((
            ReadHalf::new(self.inner.clone()),
            WriteHalf::new(self.inner),
        ))
    }
}

impl SerialStream<HalfDuplex> {
    /// Hands RTS control to the driver (RS-485 transmit enable).
    pub fn try_into_auto(self) -> io::Result<SerialStream<AutoHalfDuplex>> {
        self.inner.enable_auto_rts()?;
        Ok(self.into_direction())
    }

    /// Call [`flush_hardware`](SerialStream::flush_hardware) first if RTS must
    /// not change until your data has been sent.
    pub fn set_rts(&mut self, level: bool) -> io::Result<()> {
        self.inner.set_rts(level)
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
        self.inner.disable_auto_rts()?;
        Ok(self.into_direction())
    }
}

impl TryFrom<SerialStream<AutoHalfDuplex>> for SerialStream<HalfDuplex> {
    type Error = io::Error;
    fn try_from(value: SerialStream<AutoHalfDuplex>) -> Result<Self, Self::Error> {
        value.try_into_manual()
    }
}
