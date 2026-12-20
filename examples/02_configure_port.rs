//! Example 02: Configuring a Port.
//! Run with: `cargo run --example 02_configure_port -- COM3 COM6`
//!
//! This example builds a `SerialConfig` with a non-default speed and framing,
//! opens both ends of the pair with it, then sets timeouts on the streams.
//!
//! ## Note
//!
//! Both ends must use the same baud rate, data bits, parity and stop bits.
//! A mismatch doesn't fail; the receiver just gets garbage.
//!
//! Timeouts aren't part of the config. They belong to each stream, as with
//! `TcpStream`, and a new stream has none.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a virtual pair (com0com on Windows, socat on Linux and
//! macOS). Pass their names as the two arguments (default `COM3` and `COM6`;
//! on Linux and macOS, paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use serial_stream::blocking::{Read, SerialStream, Write};
use serial_stream::{BaudRate, DataBits, FlowControl, Parity, Result, SerialConfig, StopBits};
use std::time::Duration;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    // 1. Build one set of line settings: 115200 baud, 8 data bits, even parity, 1 stop bit.
    let settings = |port: String| {
        SerialConfig::new(port)
            .with_baud_rate(BaudRate::B115200)
            .with_data_bits(DataBits::Eight)
            .with_parity(Parity::Even)
            .with_stop_bits(StopBits::One)
            .with_flow_control(FlowControl::None)
    };

    let config_a = settings(port_a);
    println!(
        "Opening {} at {} baud, parity {:?}...",
        config_a.port(),
        config_a.baud_rate().as_u32(),
        config_a.parity()
    );

    // 2. Open both ends with the same settings.
    let mut sender = SerialStream::open(config_a)?;
    let mut receiver = SerialStream::open(settings(port_b))?;

    // 3. Set timeouts on the streams, so a missing cable doesn't hang the example.
    sender.set_write_timeout(Duration::from_secs(2))?;
    receiver.set_read_timeout(Duration::from_secs(2))?;
    println!("Receiver read timeout: {:?}", receiver.read_timeout()?);

    // 4. Send and receive at the new speed.
    sender.write_all(b"8E1 at 115200")?;
    let mut buf = [0; 13];
    receiver.read_exact(&mut buf)?;
    println!("Received: {}", String::from_utf8_lossy(&buf));

    Ok(())
}
