//! Example 16: Measuring Throughput.
//! Run with: `cargo run --release --example 16_throughput -- COM3 COM6 921600`
//!
//! This example sends data from one port to the other and reports how fast it
//! went, twice:
//!
//! 1. In large writes, which shows whether the adapter keeps the line busy.
//!    Close to 100% of the line rate is good.
//! 2. One byte per `write` call, which shows the cost of each call. A
//!    protocol that writes tiny messages runs at this rate, whatever the baud
//!    rate allows.
//!
//! Every byte is checked on the way in, so a fast result is also a correct
//! one.
//!
//! ## Note
//!
//! The line rate is the baud rate divided by 10: each byte takes a start bit,
//! 8 data bits and a stop bit. USB adapters send in packets, so the
//! one-byte-per-call rate depends as much on the adapter and USB as on this
//! crate. Run with `--release` for numbers worth comparing.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names and a baud rate as the arguments (default `COM3`,
//! `COM6` and 115200; on Linux and macOS, paths such as `/dev/ttyUSB0` or
//! `/dev/cu.usbserial-130`). A virtual pair ignores the baud rate, so it
//! measures the crate and the OS alone.

use serial_stream::blocking::{Read, SerialStream, Write};
use serial_stream::{BaudRate, ErrorKind, Result, SerialConfig};
use std::io;
use std::thread;
use std::time::{Duration, Instant};

/// How long each phase sends for, at the line rate.
const PHASE: Duration = Duration::from_secs(2);

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());
    let baud: u32 = match args.next() {
        Some(baud) => baud
            .parse()
            .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "baud rate must be a number"))?,
        None => 115_200,
    };

    // 1. Open both ends at the chosen speed.
    let config =
        |port: &str| SerialConfig::new(port.to_owned()).with_baud_rate(BaudRate::new(baud));
    let mut sender = SerialStream::open(config(&port_a))?;
    let mut receiver = SerialStream::open(config(&port_b))?;
    // Timeouts on both ends, so a lost byte or a stuck reader ends the
    // example with an error instead of waiting forever.
    receiver.set_read_timeout(Duration::from_secs(2))?;
    sender.set_write_timeout(Duration::from_secs(2))?;

    let line_rate = f64::from(baud) / 10.0;
    let bytes = (line_rate * PHASE.as_secs_f64()) as usize;
    println!("{port_a} -> {port_b} at {baud} baud: line rate {line_rate:.0} bytes/s");

    // 2. Large writes.
    let elapsed = measure(&mut sender, &mut receiver, bytes, bytes)?;
    report("large writes", bytes, elapsed, line_rate);

    // 3. One byte per call. Fewer bytes, as this can be much slower.
    let small = bytes / 4;
    let elapsed = measure(&mut sender, &mut receiver, small, 1)?;
    report("1-byte writes", small, elapsed, line_rate);
    println!(
        "    {:.1} µs per write call",
        elapsed.as_secs_f64() * 1e6 / small as f64
    );
    Ok(())
}

/// Sends `total` bytes in writes of `chunk` bytes while another thread reads
/// and checks them. Returns the time from the first write to the last byte
/// received.
fn measure(
    sender: &mut SerialStream,
    receiver: &mut SerialStream,
    total: usize,
    chunk: usize,
) -> io::Result<Duration> {
    let data: Vec<u8> = (0..total).map(|i| i as u8).collect();
    thread::scope(|scope| {
        let reading = scope.spawn(|| receive(receiver, total));
        let start = Instant::now();
        let sent = data
            .chunks(chunk)
            .try_for_each(|piece| sender.write_all(piece))
            .map_err(|err| labelled("sending", err));
        // The reader's error explains a failed send, so report it first.
        reading
            .join()
            .expect("the reader thread panicked")
            .map_err(|err| labelled("receiving", err))?;
        sent?;
        Ok(start.elapsed())
    })
}

/// Reads `total` bytes, checking each one matches what was sent.
fn receive(receiver: &mut SerialStream, total: usize) -> io::Result<()> {
    let mut buf = [0u8; 4096];
    let mut received = 0;
    while received < total {
        let want = (total - received).min(buf.len());
        let n = receiver.read(&mut buf[..want])?;
        for (i, &byte) in buf[..n].iter().enumerate() {
            let expected = (received + i) as u8;
            if byte != expected {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    format!(
                        "byte {} was {byte:#04x}, expected {expected:#04x}",
                        received + i
                    ),
                ));
            }
        }
        received += n;
    }
    Ok(())
}

/// Says which side failed, keeping the error's kind.
fn labelled(side: &str, err: io::Error) -> io::Error {
    io::Error::new(err.kind(), format!("{side}: {err}"))
}

fn report(what: &str, bytes: usize, elapsed: Duration, line_rate: f64) {
    let rate = bytes as f64 / elapsed.as_secs_f64();
    println!(
        "{what:>14}: {bytes} bytes in {:.2} s = {rate:.0} bytes/s ({:.0}% of the line rate)",
        elapsed.as_secs_f64(),
        rate / line_rate * 100.0
    );
}
