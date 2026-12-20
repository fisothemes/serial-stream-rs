//! Example 13: Framed Messages with Tokio Codecs.
//! Run with: `cargo run --example 13_tokio_codec --features tokio -- COM3 COM6`
//!
//! This example wraps each port in a tokio-util `Framed`, which turns the byte
//! stream into a stream of whole messages to read and a sink of messages to
//! write. The codec reassembles messages that arrive in pieces, and splits
//! reads that hold several.
//!
//! ## Note
//!
//! `LinesCodec` splits on `\n`. For another delimiter, use
//! `AnyDelimiterCodec::new_with_max_length(b";".to_vec(), b";".to_vec(), 1024)`,
//! and for binary messages with a length prefix, `LengthDelimitedCodec`.
//! Always set a maximum length, so a missing delimiter can't grow the buffer
//! without limit.
//!
//! Needs `tokio-util` with the `codec` feature, plus `futures-util` (or
//! `futures`) for `StreamExt` and `SinkExt`.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use futures_util::{SinkExt, StreamExt};
use serial_stream::Result;
use serial_stream::tokio::SerialStream;
use std::io;
use std::time::Duration;
use tokio_util::codec::{Framed, LinesCodec};

/// The longest line either side accepts, so a missing `\n` can't grow the
/// buffer without limit.
const MAX_LINE: usize = 1024;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    // 1. Frame both ports as lines, with a limit per line. A codec is
    //    cheap to clone, so both ports can start from the same one.
    let codec = LinesCodec::new_with_max_length(MAX_LINE);
    let mut client = Framed::new(SerialStream::open(&port_a)?, codec.clone());
    let mut device = Framed::new(SerialStream::open(&port_b)?, codec);

    // 2. The "device" answers every line it receives, until "bye".
    let device_task = tokio::spawn(async move {
        while let Some(request) = device.next().await {
            let request = request.map_err(io::Error::other)?;
            device
                .send(format!("ok: {request}"))
                .await
                .map_err(io::Error::other)?;
            if request == "bye" {
                break;
            }
        }
        Ok::<_, io::Error>(())
    });

    // 3. Send each request as a whole line (`send` also flushes) and wait for
    //    its reply, giving up after 2 seconds.
    for request in ["status", "version", "bye"] {
        client.send(request).await.map_err(io::Error::other)?;
        println!("Sent:  {request}");

        match tokio::time::timeout(Duration::from_secs(2), client.next()).await {
            Ok(Some(reply)) => println!("Reply: {}", reply.map_err(io::Error::other)?),
            Ok(None) => break,
            Err(_) => {
                println!("No reply within 2 s. Are the ports connected?");
                break;
            }
        }
    }

    // 4. A split stream works too: wrap the halves in `FramedRead` and
    //    `FramedWrite` to read and write from different tasks.
    device_task.await.map_err(io::Error::other)??;
    Ok(())
}
