//! Example 18: A Hex Monitor.
//! Run with: `cargo run --example 18_hex_monitor -- COM3 9600`
//!
//! This example prints everything that arrives on a port, in hex and as text,
//! with the time each piece arrived. It's the tool to reach for when a
//! device's protocol is unknown, or doesn't behave as documented.
//!
//! ```text
//!    1.010 s  48 65 6c 6c 6f 0d 0a                              Hello..
//!    1.310 s  00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f   ................
//!             10 11 12 13 14 15 16 17                            ........
//! ```
//!
//! ## Note
//!
//! Each line is what one `read` returned, so a gap between lines is a gap on
//! the wire. Bytes that aren't printable text show as `.` in the text column.
//!
//! ## PREREQUISITE
//!
//! A port with a device sending data, or two ports wired to each other with a
//! terminal (such as PuTTY) typing into the other one. Pass the port name and
//! baud rate as the arguments (default `COM3` and 9600). Press Ctrl+C to stop.

use serial_stream::blocking::{Read, SerialStream};
use serial_stream::{BaudRate, ErrorKind, Result, SerialConfig};
use std::time::{Duration, Instant};

/// Bytes per printed line.
const WIDTH: usize = 16;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port = args.next().unwrap_or_else(|| "COM3".to_owned());
    let baud: u32 = args.next().and_then(|b| b.parse().ok()).unwrap_or(9600);

    let config = SerialConfig::new(port.as_str()).with_baud_rate(BaudRate::new(baud));
    let mut stream = SerialStream::open(config)?;
    // A timeout lets Ctrl+C and errors through even when nothing arrives.
    stream.set_read_timeout(Duration::from_secs(1))?;
    println!("Watching {port} at {baud} baud. Press Ctrl+C to stop.");

    let start = Instant::now();
    let mut buf = [0; 1024];
    loop {
        let n = match stream.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::TimedOut => continue,
            Err(e) => return Err(e),
        };
        let seconds = start.elapsed().as_secs_f64();
        for (i, line) in buf[..n].chunks(WIDTH).enumerate() {
            // Only the first line of a read gets the time.
            let time = if i == 0 {
                format!("{seconds:8.3} s")
            } else {
                String::new()
            };
            println!(
                "{time:>10}  {:<width$}  {}",
                hex(line),
                text(line),
                width = WIDTH * 3
            );
        }
    }
}

/// `bytes` as hex pairs: `48 65 6c`.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x} ")).collect()
}

/// `bytes` as text, with `.` for anything that isn't printable ASCII.
fn text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '.'
            }
        })
        .collect()
}
