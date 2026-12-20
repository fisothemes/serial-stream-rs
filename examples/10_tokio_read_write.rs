//! Example 10: Async Reading and Writing with Tokio.
//! Run with: `cargo run --example 10_tokio_read_write --features tokio -- COM3 COM6`
//!
//! This example is example 01 in async form: write on one port, read on the
//! other, with `tokio::time::timeout` in place of a read timeout.
//!
//! ## Note
//!
//! Like tokio's `TcpStream`, async streams have no read or write timeouts;
//! wrap calls in `tokio::time::timeout`. `flush` waits until the data has
//! reached the driver; `flush_hardware` also waits for the driver to send it.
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
use tokio::time::timeout;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    // 1. Open both ends. This must happen inside the runtime.
    println!("Opening {port_a} and {port_b}...");
    let mut sender = SerialStream::open(&port_a)?;
    let mut receiver = SerialStream::open(&port_b)?;

    // 2. Send a message and wait until it has reached the driver.
    let message = b"Hello from tokio!";
    sender.write_all(message).await?;
    sender.flush().await?;
    println!("Sent: {}", String::from_utf8_lossy(message));

    // 3. Read it on the other end, giving up after 2 seconds.
    let mut received = vec![0; message.len()];
    match timeout(Duration::from_secs(2), receiver.read_exact(&mut received)).await {
        Ok(result) => {
            result?;
            println!("Received: {}", String::from_utf8_lossy(&received));
        }
        Err(_) => println!("Nothing arrived within 2 s. Are the ports connected?"),
    }

    Ok(())
}
