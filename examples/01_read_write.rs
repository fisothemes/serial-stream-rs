//! Example 01: Basic Reading and Writing.
//! Run with: `cargo run --example 01_read_write -- COM3 COM6`
//!
//! This example opens both ends of a connected pair, writes a message on one
//! port and reads it back on the other.
//!
//! ## Note
//!
//! Without a read timeout, a read waits forever for the first byte. Setting
//! one makes a silent line return `ErrorKind::TimedOut` instead.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use serial_stream::blocking::{Read, SerialStream, Write};
use serial_stream::{ErrorKind, Result};
use std::time::Duration;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    // 1. Open both ends with the default settings (9600 baud, 8N1).
    println!("Opening {port_a} and {port_b}...");
    let mut sender = SerialStream::open(&port_a)?;
    let mut receiver = SerialStream::open(&port_b)?;

    // 2. Give the receiver a timeout so a missing cable doesn't hang the example.
    receiver.set_read_timeout(Duration::from_secs(2))?;

    // 3. Send a message.
    let message = b"Hello from serial-stream!";
    sender.write_all(message)?;
    println!("Sent: {}", String::from_utf8_lossy(message));

    // 4. Read it on the other end. `read_exact` keeps reading until the
    //    buffer is full, because a serial read returns whatever has arrived.
    let mut received = vec![0; message.len()];
    match receiver.read_exact(&mut received) {
        Ok(()) => println!("Received: {}", String::from_utf8_lossy(&received)),
        Err(e) if e.kind() == ErrorKind::TimedOut => {
            println!("Nothing arrived within 2 s. Are the ports connected?");
        }
        Err(e) => return Err(e),
    }

    Ok(())
}
