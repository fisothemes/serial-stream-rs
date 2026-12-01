//! Example 04: Interrupting a Blocked Reader.
//! Run with: `cargo run --example 04_purge_interrupt -- COM3`
//!
//! This example parks a reader thread on a read with no timeout, then wakes it
//! from the main thread with `purge`. It's the serial equivalent of
//! `TcpStream::shutdown`.
//!
//! ## Note
//!
//! The interrupted read returns `ErrorKind::ConnectionAborted`. `purge` also
//! throws away any data the driver had buffered in that direction.
//!
//! ## PREREQUISITE
//!
//! One port that nothing is sending to. Pass its name as the argument
//! (default `COM3`).

use serial_stream::blocking::{BufRead, BufReader, SerialStream};
use serial_stream::{ErrorKind, Purge, Result};
use std::thread;
use std::time::Duration;

fn main() -> Result<()> {
    let port = std::env::args().nth(1).unwrap_or_else(|| "COM3".to_owned());

    // 1. Open and split. Neither half has a timeout, so a read waits forever.
    let (reader, writer) = SerialStream::open(port.as_str())?.try_split()?;

    // 2. The reader thread blocks waiting for a line that never comes.
    let blocked = thread::spawn(move || {
        let mut line = String::new();
        println!("Reader: waiting for a line...");
        match BufReader::new(reader).read_line(&mut line) {
            Ok(_) => println!("Reader: got {line:?}"),
            Err(e) if e.kind() == ErrorKind::ConnectionAborted => {
                println!("Reader: interrupted by purge ({e})");
            }
            Err(e) => println!("Reader: failed ({e})"),
        }
    });

    // 3. A second later, abort the pending read from the main thread.
    thread::sleep(Duration::from_secs(1));
    println!("Main: purging reads");
    writer.purge(Purge::Read)?;

    // 4. The reader thread wakes up and exits.
    blocked.join().expect("reader thread panicked");
    println!("Main: reader thread has exited");

    Ok(())
}
