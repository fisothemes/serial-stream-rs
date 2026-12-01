use super::sys::InnerStream;
use super::{ReadHalf, WriteHalf};
use crate::{AutoHalfDuplex, Direction, FullDuplex, HalfDuplex, Port, Purge, SerialConfig};
use std::io::{self, Read, Write};
use std::marker::PhantomData;
use std::time::Duration;

/// A blocking serial port, used like a `std::net::TcpStream`.
///
/// `D` is the direction typestate: [`FullDuplex`] streams can be split,
/// [`HalfDuplex`] streams expose manual RTS control, and [`AutoHalfDuplex`]
/// streams leave RTS to the driver.
///
/// ```no_run
/// use serial_stream::blocking::{Read, SerialStream, Write};
///
/// let mut stream = SerialStream::open("COM3")?;
/// stream.set_read_timeout(std::time::Duration::from_secs(1))?;
///
/// stream.write_all(b"ping")?;
/// let mut buf = [0; 64];
/// let n = stream.read(&mut buf)?;
/// println!("{:?}", &buf[..n]);
/// # Ok::<(), std::io::Error>(())
/// ```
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
    /// Fails with [`ErrorKind::PermissionDenied`](io::ErrorKind::PermissionDenied)
    /// if another program has the port open.
    ///
    /// The stream opens in the config's direction mode:
    ///
    /// ```no_run
    /// use serial_stream::SerialConfig;
    /// use serial_stream::blocking::{SerialStream, Write};
    ///
    /// let config = SerialConfig::new("COM3").into_half_duplex().into_auto();
    /// let mut bus = SerialStream::open(config)?; // SerialStream<AutoHalfDuplex>
    /// bus.write_all(b"POLL")?;
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn open<P: AsRef<str>>(config: impl Into<SerialConfig<P, D>>) -> io::Result<Self> {
        Ok(Self::from_inner(InnerStream::open(&config.into())?))
    }

    /// Discards buffered data and aborts pending operations in that direction.
    ///
    /// A read or write blocked on another thread returns
    /// [`ErrorKind::ConnectionAborted`](io::ErrorKind::ConnectionAborted).
    pub fn purge(&self, what: Purge) -> io::Result<()> {
        self.inner.purge(what)
    }

    /// Sets how long a read waits for the first byte. `None`, the default,
    /// waits forever.
    /// A zero duration is rejected. A read that times out returns
    /// [`ErrorKind::TimedOut`](io::ErrorKind::TimedOut).
    pub fn set_read_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner.set_read_timeout(timeout.into())
    }

    /// Sets how long a write may take. `None`, the default, waits forever. A zero duration
    /// is rejected.
    pub fn set_write_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner.set_write_timeout(timeout.into())
    }

    /// The current read timeout.
    pub fn read_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner.read_timeout())
    }

    /// The current write timeout.
    pub fn write_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner.write_timeout())
    }

    /// Bytes received by the driver and not yet read.
    pub fn bytes_to_read(&self) -> io::Result<usize> {
        self.inner.bytes_to_read()
    }

    /// Bytes written but not yet sent by the driver.
    pub fn bytes_to_write(&self) -> io::Result<usize> {
        self.inner.bytes_to_write()
    }

    /// Blocks until the driver has sent everything written so far.
    ///
    /// Some USB adapters report this before the last bit has left the wire.
    pub fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner.flush_hardware()
    }

    fn from_inner(inner: InnerStream) -> Self {
        Self {
            inner,
            _direction: PhantomData,
        }
    }

    /// Moves the open port into another direction typestate.
    fn into_direction<E: Direction>(self) -> SerialStream<E> {
        SerialStream::from_inner(self.inner)
    }
}

crate::handle::impl_as_handle!(SerialStream<D>);

impl<D: Direction> Read for SerialStream<D> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl<D: Direction> Write for SerialStream<D> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    /// There is no user-space buffer, so this does nothing. Use
    /// [`flush_hardware`](SerialStream::flush_hardware) to wait for the UART.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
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
    /// Splits the stream into halves that can move to different threads.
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

    /// Sets the RTS line. Call [`flush_hardware`](SerialStream::flush_hardware)
    /// first if RTS must not change until your data has been sent.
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
