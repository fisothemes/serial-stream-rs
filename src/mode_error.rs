//! The error from a failed mode switch, which keeps the stream.

use std::error::Error;
use std::fmt;
use std::io;

/// A failed [`try_into_auto`](crate::blocking::SerialStream::try_into_auto) or
/// [`try_into_manual`](crate::blocking::SerialStream::try_into_manual): the
/// error, plus the stream, still open and in the mode it had.
///
/// Converts into [`io::Error`] (dropping the stream), so `?` works in a
/// function returning `io::Result`.
///
/// ```no_run
/// use serial_stream::blocking::SerialStream;
/// use serial_stream::{ErrorKind, SerialConfig};
///
/// let bus = SerialStream::open(SerialConfig::new("/dev/ttyS0").into_half_duplex())?;
/// let bus = match bus.try_into_auto() {
///     Ok(auto) => {
///         // The driver switches RTS from here on.
///         # drop(auto);
///         return Ok(());
///     }
///     // No RS-485 mode on this port: carry on switching RTS by hand.
///     Err(err) if err.kind() == ErrorKind::Unsupported => err.into_stream(),
///     Err(err) => return Err(err.into()),
/// };
/// # drop(bus);
/// # Ok::<(), std::io::Error>(())
/// ```
pub struct ModeChangeError<S> {
    stream: S,
    error: io::Error,
}

impl<S> ModeChangeError<S> {
    pub(crate) fn new(stream: S, error: io::Error) -> Self {
        Self { stream, error }
    }

    /// Why the switch failed.
    pub fn error(&self) -> &io::Error {
        &self.error
    }

    /// The error's kind, such as `Unsupported` for a port without RS-485 mode
    /// or `ResourceBusy` while copies of the controls exist.
    pub fn kind(&self) -> io::ErrorKind {
        self.error.kind()
    }

    /// The stream, unchanged.
    pub fn into_stream(self) -> S {
        self.stream
    }

    /// The stream and the error.
    pub fn into_parts(self) -> (S, io::Error) {
        (self.stream, self.error)
    }
}

impl<S> fmt::Debug for ModeChangeError<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModeChangeError")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl<S> fmt::Display for ModeChangeError<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

impl<S> Error for ModeChangeError<S> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.error.source()
    }
}

impl<S> From<ModeChangeError<S>> for io::Error {
    fn from(err: ModeChangeError<S>) -> Self {
        err.error
    }
}
