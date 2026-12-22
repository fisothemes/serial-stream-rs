use super::sys::InnerStream;
use super::{LineControls, ReadHalf, WriteHalf};
use crate::{Direction, Purge, SerialConfig};
use std::io::{self, Read, Write};
use std::time::Duration;

crate::stream::define_stream! {
    /// A blocking serial port, used like a `std::net::TcpStream`.
    ///
    /// If the adapter is unplugged, every call fails with
    /// [`ErrorKind::NotConnected`](io::ErrorKind::NotConnected). Drop the stream
    /// and open the port again once it's back; until then `open` fails with
    /// [`ErrorKind::NotFound`](io::ErrorKind::NotFound).
    ///
    /// Each `write` goes to the driver as one call. On Windows, a USB
    /// adapter's driver sends each call as its own USB transfer, which can
    /// take far longer than the bytes themselves. Collect small writes into
    /// one buffer, or wrap the stream in a [`BufWriter`](std::io::BufWriter),
    /// rather than writing a byte at a time.
    ///
    /// `D` is the direction typestate: [`FullDuplex`](crate::FullDuplex)
    /// streams can be split, [`HalfDuplex`](crate::HalfDuplex) streams let you
    /// drive RTS through their [`line_controls`](SerialStream::line_controls),
    /// and [`AutoHalfDuplex`](crate::AutoHalfDuplex) streams leave RTS to the
    /// driver.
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
    /// waits forever. A zero duration is rejected. A read that times out
    /// returns [`ErrorKind::TimedOut`](io::ErrorKind::TimedOut) on every
    /// platform; `TcpStream` returns `WouldBlock` on Unix. The change applies
    /// from the next read, not to one already waiting.
    ///
    /// The timeout applies to each `read` call, not to a whole message.
    /// `read_exact` calls `read` until the buffer is full, so it can take
    /// several timeouts in total, and if one of its reads times out, the bytes
    /// it had already read are lost. To keep them, read into your own buffer,
    /// or use `BufReader::read_until`, which keeps what it read when it fails.
    pub fn set_read_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner().set_read_timeout(timeout.into())
    }

    /// Sets how long a write may take. `None`, the default, waits forever. A
    /// zero duration is rejected. A write that times out before sending
    /// anything returns [`ErrorKind::TimedOut`](io::ErrorKind::TimedOut); one
    /// that sent part of the buffer returns the count sent. The change applies
    /// from the next write.
    ///
    /// A write waits while nothing takes the data: with hardware flow control
    /// while the other end holds CTS low, or on a virtual port pair whose other
    /// end is closed. Set a write timeout if that must not block forever.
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
    /// On macOS, Apple's FTDI driver can report it late instead: after many
    /// small writes, this can take up to 30 s.
    ///
    /// Through a `BufWriter`, call `flush()` first so the buffered bytes reach
    /// the driver, then `get_mut().flush_hardware()`.
    pub fn flush_hardware(&mut self) -> io::Result<()> {
        self.inner().flush_hardware()
    }
}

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
