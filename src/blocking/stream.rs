use super::sys::InnerStream;
use super::{ReadHalf, WriteHalf};
use crate::{AutoHalfDuplex, Direction, FullDuplex, HalfDuplex, Port, Purge, SerialConfig};
use std::io::{self, Read, Write};
use std::marker::PhantomData;
use std::time::Duration;

/// A blocking serial port.
///
/// `D` is the direction typestate: [`FullDuplex`] streams can be split,
/// [`HalfDuplex`] streams expose manual RTS control, and [`AutoHalfDuplex`]
/// streams leave RTS to the driver.
#[allow(private_bounds)]
#[derive(Debug)]
pub struct SerialStream<D: Direction = FullDuplex> {
    inner: InnerStream,
    _direction: PhantomData<D>,
}

#[allow(private_bounds)]
impl<D: Direction> SerialStream<D> {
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

    pub fn set_read_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner.set_read_timeout(timeout.into())
    }

    pub fn set_write_timeout(&self, timeout: impl Into<Option<Duration>>) -> io::Result<()> {
        self.inner.set_write_timeout(timeout.into())
    }

    pub fn read_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner.read_timeout())
    }

    pub fn write_timeout(&self) -> io::Result<Option<Duration>> {
        Ok(self.inner.write_timeout())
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
