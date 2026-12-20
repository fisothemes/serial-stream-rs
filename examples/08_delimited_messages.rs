//! Example 08: Reading Delimited Messages.
//! Run with: `cargo run --example 08_delimited_messages -- COM3 COM6`
//!
//! This example reads messages that end in a delimiter byte, the most common
//! framing on serial lines. Std's `BufReader::read_until` does the work: the
//! "device" on port B sends each message in pieces, and the reader on port A
//! still gets whole messages.
//!
//! ## Note
//!
//! A serial `read` returns whatever has arrived, so one message can take
//! several reads and one read can hold several messages. Never treat a single
//! `read` as a message.
//!
//! If `read_until` times out part-way, the bytes it has already read are in
//! the buffer. Keep the buffer and call it again to carry on with the same
//! message, as step 4 does.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use serial_stream::blocking::{BufRead, BufReader, SerialStream, Write};
use serial_stream::{ErrorKind, Result};
use std::thread;
use std::time::Duration;

/// ETX ("end of text"), a common delimiter for binary protocols.
const ETX: u8 = 0x03;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    let reader = SerialStream::open(&port_a)?;
    reader.set_read_timeout(Duration::from_millis(200))?;
    let mut reader = BufReader::new(reader);

    // 1. The "device" sends three ETX-terminated messages, split into awkward
    //    pieces with pauses, the way they often arrive in practice.
    let mut device = SerialStream::open(&port_b)?;
    let sender = thread::spawn(move || -> Result<()> {
        let pieces: [&[u8]; 5] = [b"TEMP=2", b"1.5\x03PRES", b"=1013\x03", b"HUM=4", b"8\x03"];
        for piece in pieces {
            device.write_all(piece)?;
            thread::sleep(Duration::from_millis(300));
        }
        Ok(())
    });

    // 2. Read up to and including each ETX.
    let mut message = Vec::new();
    let mut received = 0;
    while received < 3 {
        match reader.read_until(ETX, &mut message) {
            Ok(0) => break,
            Ok(_) => {
                // 3. A complete message: drop the delimiter and use it.
                message.pop();
                println!("Message: {}", String::from_utf8_lossy(&message));
                message.clear();
                received += 1;
            }
            // 4. Timed out mid-message. The partial bytes are still in
            //    `message`, so just keep reading into it.
            Err(e) if e.kind() == ErrorKind::TimedOut => {
                if !message.is_empty() {
                    println!(
                        "  (waiting, have {:?} so far)",
                        String::from_utf8_lossy(&message)
                    );
                }
            }
            Err(e) => return Err(e),
        }
    }

    sender.join().expect("sender thread panicked")?;

    // For text lines ending in '\n', `reader.read_line(&mut string)` and
    // `reader.lines()` work the same way.
    Ok(())
}
