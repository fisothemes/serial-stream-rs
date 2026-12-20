//! Example 03: Splitting a Stream Across Threads.
//! Run with: `cargo run --example 03_split_threads -- COM3 COM6`
//!
//! This example splits a full-duplex stream into a `ReadHalf` and a `WriteHalf`
//! and moves the reader to its own thread. A second thread plays the device on
//! the other end and echoes every line back.
//!
//! ## Note
//!
//! Only `FullDuplex` streams can be split. Half-duplex streams have no
//! `try_split`, so two threads can't talk over each other on a shared bus.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use serial_stream::Result;
use serial_stream::blocking::{BufRead, BufReader, SerialStream, Write};
use std::thread;
use std::time::Duration;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    // 1. Start the "device" on port B: it echoes lines until it reads "bye".
    let device = SerialStream::open(&port_b)?;
    let echo = thread::spawn(move || -> Result<()> {
        let (reader, mut writer) = device.try_split()?;
        for line in BufReader::new(reader).lines() {
            let line = line?;
            writer.write_all(format!("echo: {line}\n").as_bytes())?;
            if line == "bye" {
                break;
            }
        }
        Ok(())
    });

    // 2. Open port A and split it.
    let (reader, mut writer) = SerialStream::open(&port_a)?.try_split()?;
    reader.set_read_timeout(Duration::from_secs(2))?;

    // 3. The read half prints replies on its own thread.
    let printer = thread::spawn(move || -> Result<()> {
        for line in BufReader::new(reader).lines() {
            let line = line?;
            println!("Reader thread got: {line}");
            if line == "echo: bye" {
                break;
            }
        }
        Ok(())
    });

    // 4. Meanwhile the write half sends from the main thread.
    for line in ["hello", "split streams", "bye"] {
        println!("Main thread sends: {line}");
        writer.write_all(format!("{line}\n").as_bytes())?;
        thread::sleep(Duration::from_millis(100));
    }

    printer.join().expect("reader thread panicked")?;
    echo.join().expect("echo thread panicked")?;
    Ok(())
}
