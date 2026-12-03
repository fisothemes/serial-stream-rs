use super::sys::InnerStream;
use super::{LineControls, ReadHalf, WriteHalf};
use crate::{AutoHalfDuplex, Direction, FullDuplex, HalfDuplex, Purge, SerialConfig};
use std::io::{self, Read, Write};
use std::time::Duration;

/// A blocking serial port, used like a `std::net::TcpStream`.
///
/// If the adapter is unplugged, every call fails with
/// [`ErrorKind::NotConnected`](io::ErrorKind::NotConnected). Drop the stream
/// and open the port again once it's back; until then `open` fails with
/// [`ErrorKind::NotFound`](io::ErrorKind::NotFound).
///
/// `D` is the direction typestate: [`FullDuplex`] streams can be split,
/// [`HalfDuplex`] streams let you drive RTS through their
/// [`line_controls`](SerialStream::line_controls), and [`AutoHalfDuplex`]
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
    controls: LineControls<D>,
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
        self.inner().purge(what)
    }

    /// Sets how long a read waits for the first byte. `None`, the default,
    /// waits forever.
    /// A zero duration is rejected. A read that times out returns
    /// [`ErrorKind::TimedOut`](io::ErrorKind::TimedOut).
    pub fn set_read_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner().set_read_timeout(timeout.into())
    }

    /// Sets how long a write may take. `None`, the default, waits forever. A zero duration
    /// is rejected.
    pub fn set_write_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner().set_write_timeout(timeout.into())
    }

    /// The current read timeout.
    pub fn read_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner().read_timeout())
    }

    /// The current write timeout.
    pub fn write_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner().write_timeout())
    }

    /// Bytes received by the driver and not yet read.
    pub fn bytes_to_read(&self) -> io::Result<usize> {
        self.inner().bytes_to_read()
    }

    /// Bytes written but not yet sent by the driver.
    pub fn bytes_to_write(&self) -> io::Result<usize> {
        self.inner().bytes_to_write()
    }

    /// Blocks until the driver has sent everything written so far.
    ///
    /// Some USB adapters report this before the last bit has left the wire.
    pub fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner().flush_hardware()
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

    /// Moves the open port into another direction typestate.
    fn into_direction<E: Direction>(self) -> SerialStream<E> {
        SerialStream {
            controls: self.controls.into_direction(),
        }
    }
}

crate::handle::impl_as_handle!(SerialStream<D>);

impl<D: Direction> Read for SerialStream<D> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner().read(buf)
    }
}

impl<D: Direction> Write for SerialStream<D> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner().write(buf)
    }

    /// There is no user-space buffer, so this does nothing. Use
    /// [`flush_hardware`](SerialStream::flush_hardware) to wait for the UART.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl SerialStream<FullDuplex> {
    /// Splits the stream into halves that can move to different threads.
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
