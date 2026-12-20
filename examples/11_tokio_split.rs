//! Example 11: Splitting an Async Stream Across Tasks.
//! Run with: `cargo run --example 11_tokio_split --features tokio -- COM3 COM6`
//!
//! This example is example 03 in async form. Port A is split into a reader
//! task and a writer, and a task on port B echoes every line back.
//!
//! ## Note
//!
//! The halves share one port handle, so dropping one half doesn't close the
//! port; it closes when both are gone.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use serial_stream::Result;
use serial_stream::tokio::{AsyncBufReadExt, AsyncWriteExt, BufReader, SerialStream};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    // 1. Start the "device" on port B: it echoes lines until it reads "bye".
    let (device_reader, mut device_writer) = SerialStream::open(&port_b)?.try_split()?;
    let echo = tokio::spawn(async move {
        let mut lines = BufReader::new(device_reader).lines();
        while let Some(line) = lines.next_line().await? {
            device_writer
                .write_all(format!("echo: {line}\n").as_bytes())
                .await?;
            device_writer.flush().await?;
            if line == "bye" {
                break;
            }
        }
        Ok::<_, std::io::Error>(())
    });

    // 2. Open port A and split it.
    let (reader, mut writer) = SerialStream::open(&port_a)?.try_split()?;

    // 3. The read half prints replies in its own task.
    let printer = tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Some(line) = lines.next_line().await? {
            println!("Reader task got: {line}");
            if line == "echo: bye" {
                break;
            }
        }
        Ok::<_, std::io::Error>(())
    });

    // 4. Meanwhile the write half sends from the main task.
    for line in ["hello", "split streams", "bye"] {
        println!("Main task sends: {line}");
        writer.write_all(format!("{line}\n").as_bytes()).await?;
        writer.flush().await?;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // 5. Wait for both tasks, but don't hang if the ports aren't connected.
    let both = async { (printer.await, echo.await) };
    match tokio::time::timeout(Duration::from_secs(2), both).await {
        Ok((printer, echo)) => {
            printer.map_err(std::io::Error::other)??;
            echo.map_err(std::io::Error::other)??;
        }
        Err(_) => println!("No echo within 2 s. Are the ports connected?"),
    }

    Ok(())
}
