//! Example 19: Commands with Replies, Timeouts and Retries.
//! Run with: `cargo run --example 19_command_retry -- COM3 COM6`
//!
//! This example sends commands to a device and waits for each reply, trying
//! again when a reply doesn't come in time. Most device drivers have this
//! shape: send a command, wait for the answer, retry a few times, then give
//! up with an error.
//!
//! A simulated device runs on the second port. It answers each command with
//! `OK <command>`, but ignores every third one, so you can watch the retries.
//!
//! ## Note
//!
//! Before each attempt, `ask` purges what's waiting to be read, so a late
//! reply to an earlier attempt can't be taken for the answer to this one.
//!
//! The timeout covers the whole reply, not each `read`: a reply that arrives
//! a byte at a time still has to finish in time.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).
//! To talk to a real device, delete the simulated one and change the commands.

use serial_stream::blocking::{Read, SerialStream, Write};
use serial_stream::{ErrorKind, Purge, Result};
use std::io;
use std::thread;
use std::time::{Duration, Instant};

/// How long to wait for each reply.
const REPLY_TIMEOUT: Duration = Duration::from_millis(500);
/// How many times to send a command before giving up.
const ATTEMPTS: u32 = 3;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let app_port = args.next().unwrap_or_else(|| "COM3".to_owned());
    let device_port = args.next().unwrap_or_else(|| "COM6".to_owned());

    let mut device = SerialStream::open(device_port.as_str())?;
    thread::spawn(move || simulate_device(&mut device));

    let mut stream = SerialStream::open(app_port.as_str())?;
    for command in ["VERSION", "TEMP", "STATUS", "RESET"] {
        match ask(&mut stream, command) {
            Ok(reply) => println!("{command} -> {reply}"),
            Err(e) => println!("{command} failed: {e}"),
        }
    }
    Ok(())
}

/// Sends `command` and returns the reply line, trying up to `ATTEMPTS` times.
fn ask(stream: &mut SerialStream, command: &str) -> io::Result<String> {
    for attempt in 1..=ATTEMPTS {
        stream.purge(Purge::Read)?;
        stream.write_all(format!("{command}\n").as_bytes())?;
        match read_line(stream, REPLY_TIMEOUT) {
            Ok(reply) => return Ok(reply),
            Err(e) if e.kind() == ErrorKind::TimedOut => {
                println!("  no reply to {command} (attempt {attempt} of {ATTEMPTS})");
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        ErrorKind::TimedOut,
        format!("no reply after {ATTEMPTS} attempts"),
    ))
}

/// Reads up to a `\n`, failing with `TimedOut` if the whole line hasn't
/// arrived within `timeout`.
fn read_line(stream: &mut SerialStream, timeout: Duration) -> io::Result<String> {
    let deadline = Instant::now() + timeout;
    let mut line = Vec::new();
    let mut buf = [0; 64];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(left)?;
        let n = stream.read(&mut buf)?;
        line.extend_from_slice(&buf[..n]);
        if let Some(end) = line.iter().position(|&b| b == b'\n') {
            line.truncate(end);
            return Ok(String::from_utf8_lossy(&line).trim_end().to_owned());
        }
    }
}

/// Answers each command line with `OK <command>`, ignoring every third one.
fn simulate_device(device: &mut SerialStream) {
    let mut received = 0;
    let mut buf = [0; 64];
    let mut line = Vec::new();
    while let Ok(n) = device.read(&mut buf) {
        line.extend_from_slice(&buf[..n]);
        while let Some(end) = line.iter().position(|&b| b == b'\n') {
            let command: Vec<u8> = line.drain(..=end).collect();
            received += 1;
            if received % 3 == 0 {
                continue; // Pretend this one got lost.
            }
            let reply = format!("OK {}\n", String::from_utf8_lossy(&command).trim_end());
            if device.write_all(reply.as_bytes()).is_err() {
                return;
            }
        }
    }
}
