//! Async serial ports for tokio. Needs the `tokio` feature.
//!
//! The API mirrors [`blocking`](crate::blocking), with these differences:
//!
//! - There are no read or write timeouts, as with tokio's `TcpStream`. Wrap
//!   calls in `tokio::time::timeout`. Writes need one too if nothing may take
//!   the data, for example on a virtual port pair whose other end is closed.
//! - To stop a pending read or write, drop its future (for example with
//!   `tokio::select!`). `purge` only discards data already accepted: a write
//!   still waiting to be accepted goes out after the purge.
//! - `shutdown` only flushes. A serial port has no half-close, so the port stays
//!   open and later writes still work.
//! - There are no `bytes_to_read`/`bytes_to_write`. The stream reads ahead into
//!   its own buffer, so the driver's counts would miss data that has arrived.
//!
//! For other async runtimes, use the blocking stream on its own thread, as
//! [Other Async Runtimes](crate#other-async-runtimes) shows.

mod line_controls;
mod read_half;
mod stream;
mod sys;
mod write_half;

pub use ::tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
    BufWriter,
};
pub use line_controls::LineControls;
pub use read_half::ReadHalf;
pub use stream::SerialStream;
pub use write_half::WriteHalf;
