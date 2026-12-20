//! Example 05: Manual Half-Duplex with RTS.
//! Run with: `cargo run --example 05_half_duplex_manual_rts -- COM3 COM6`
//!
//! This example opens port A in manual half-duplex mode and drives RTS by hand
//! around each transmission, the way you would switch an RS-485 transceiver
//! between sending and receiving.
//!
//! ## Note
//!
//! `flush_hardware` waits until the driver reports its transmit buffer empty.
//! Some USB adapters report that before the last bit has left the wire, so
//! dropping RTS straight after can clip the end of a message on a real RS-485
//! bus. If your adapter does RS-485 in hardware, use it instead.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a com0com virtual pair on Windows. Socat pairs on
//! Linux and macOS have no modem lines, so use real adapters there. Pass their
//! names as the two arguments (default `COM3` and `COM6`; on Linux and macOS,
//! paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`). On RS-232 the RTS changes aren't
//! visible without a scope or a breakout with LEDs, but the data still arrives.

use serial_stream::blocking::{Read, SerialStream, Write};
use serial_stream::{Result, SerialConfig};
use std::time::Duration;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    // 1. Open port A in manual half-duplex mode, with RTS low (receiving).
    let config = SerialConfig::new(&port_a)
        .with_rts(false)
        .into_half_duplex();
    let mut bus = SerialStream::open(config)?;
    let mut listener = SerialStream::open(&port_b)?;
    listener.set_read_timeout(Duration::from_secs(2))?;

    for request in [&b"READ TEMP\n"[..], b"READ PRESSURE\n"] {
        // 2. Raise RTS to take the bus, send, and wait for the driver to finish.
        bus.line_controls().set_rts(true)?;
        bus.write_all(request)?;
        bus.flush_hardware()?;

        // 3. Drop RTS to hand the bus back.
        bus.line_controls().set_rts(false)?;
        print!("Sent with RTS raised: {}", String::from_utf8_lossy(request));

        // 4. The other end receives the request.
        let mut buf = vec![0; request.len()];
        listener.read_exact(&mut buf)?;
        print!("Other end received:   {}", String::from_utf8_lossy(&buf));
    }

    // `bus.try_split()` doesn't exist here: half-duplex streams can't be split.
    Ok(())
}
