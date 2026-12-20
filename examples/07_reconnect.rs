//! Example 07: Reconnecting After an Unplug.
//! Run with: `cargo run --example 07_reconnect -- COM3`
//!
//! This example reads from a port and, when the adapter is unplugged, waits for
//! it to come back and opens it again.
//!
//! ## Note
//!
//! While the adapter is unplugged, every call on the open stream fails with
//! `ErrorKind::NotConnected`, and opening the port fails with
//! `ErrorKind::NotFound`. Windows and macOS give an adapter the same name when
//! it comes back in the same USB socket. Linux usually does too, but gives it
//! a new `/dev/ttyUSB` number if something still has the old port open, which
//! is why this example drops the old stream before reopening.
//!
//! ## PREREQUISITE
//!
//! A USB serial adapter. Unplug it and plug it back in while the example runs.
//! Press Ctrl+C to stop.

use serial_stream::blocking::{Read, SerialStream};
use serial_stream::{ErrorKind, Result};
use std::thread::sleep;
use std::time::Duration;

fn main() -> Result<()> {
    let port = std::env::args().nth(1).unwrap_or_else(|| "COM3".to_owned());

    loop {
        // 1. Open the port, waiting for it to appear.
        let mut stream = open_when_present(&port);
        stream.set_read_timeout(Duration::from_secs(1))?;
        println!("Connected to {port}. Unplug the adapter to test reconnecting.");

        // 2. Read until the adapter goes away.
        let mut buf = [0; 256];
        loop {
            match stream.read(&mut buf) {
                Ok(n) => println!("Received {n} bytes"),
                Err(e) if e.kind() == ErrorKind::TimedOut => continue,
                Err(e) if e.kind() == ErrorKind::NotConnected => {
                    println!("Disconnected: {e}");
                    break;
                }
                Err(e) => return Err(e),
            }
        }

        // 3. The dead stream is dropped here, closing its handle, and the
        //    outer loop opens the port again.
    }
}

/// Tries to open `port` until it succeeds.
fn open_when_present(port: &str) -> SerialStream {
    let mut waiting = false;
    loop {
        match SerialStream::open(port) {
            Ok(stream) => return stream,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                if !waiting {
                    println!("Waiting for {port} to be plugged in...");
                    waiting = true;
                }
                sleep(Duration::from_millis(500));
            }
            // Anything else, such as another program holding the port: report it and retry.
            Err(e) => {
                println!("Couldn't open {port}: {e}");
                sleep(Duration::from_secs(1));
            }
        }
    }
}
