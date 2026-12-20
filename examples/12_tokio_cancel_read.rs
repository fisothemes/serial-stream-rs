//! Example 12: Cancelling an Async Read.
//! Run with: `cargo run --example 12_tokio_cancel_read --features tokio -- COM3 COM6`
//!
//! This example is the async counterpart of example 04. Instead of `purge`, a
//! pending read is cancelled by dropping its future, here with `tokio::select!`.
//! The stream stays usable afterwards, and no data is lost.
//!
//! ## Note
//!
//! Reads are cancel-safe: bytes that arrive while a read is being cancelled
//! wait for the next read.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use serial_stream::Result;
use serial_stream::tokio::{AsyncReadExt, AsyncWriteExt, SerialStream};
use std::time::Duration;
use tokio::time::sleep;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    let mut reader = SerialStream::open(&port_a)?;
    let mut sender = SerialStream::open(&port_b)?;
    let mut buf = [0; 64];

    // 1. Race a read against a 1 second "shutdown" signal. Nothing is sent,
    //    so the signal wins and the read future is dropped.
    tokio::select! {
        result = reader.read(&mut buf) => println!("Read finished first: {:?}", result.map(|n| &buf[..n])),
        _ = sleep(Duration::from_secs(1)) => println!("Shutdown signal: read cancelled"),
    }

    // 2. The stream still works. Send something and read it.
    sender.write_all(b"still here").await?;
    sender.flush().await?;

    let mut message = [0; 10];
    tokio::time::timeout(Duration::from_secs(2), reader.read_exact(&mut message)).await??;
    println!("Next read got: {}", String::from_utf8_lossy(&message));

    Ok(())
}
