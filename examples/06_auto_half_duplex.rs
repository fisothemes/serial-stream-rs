//! Example 06: Automatic Half-Duplex (RS-485).
//! Run with: `cargo run --example 06_auto_half_duplex -- COM3 COM6`
//!
//! This example moves an open port from manual RTS control to automatic mode,
//! where the driver raises RTS while it sends, then back again. The port stays
//! open through each switch.
//!
//! ## Note
//!
//! Windows only supports plain RTS toggling: asking for RTS delays, inverted
//! RTS or bus termination returns `ErrorKind::Unsupported`, which step 1 shows.
//! Many USB adapters (CH340 included) ignore RTS toggle mode and only do
//! RS-485 if the adapter has it built in.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a com0com virtual pair. Pass their names as the two
//! arguments (default `COM3` and `COM6`).

use serial_stream::blocking::{Read, SerialStream, Write};
use serial_stream::{ErrorKind, Result, SerialConfig};
use std::time::Duration;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    // 1. RS-485 timing options aren't available everywhere. Check what this OS says.
    let with_delay = SerialConfig::new(port_a.as_str())
        .into_half_duplex()
        .into_auto()
        .with_delay_before_send(Duration::from_millis(1));
    match SerialStream::open(with_delay) {
        Ok(_) => println!("RTS delays are supported here."),
        Err(e) if e.kind() == ErrorKind::Unsupported => println!("RTS delays: {e}"),
        Err(e) => return Err(e),
    }

    // 2. Open in manual half-duplex mode, then hand RTS to the driver.
    let manual = SerialStream::open(SerialConfig::new(port_a.as_str()).into_half_duplex())?;
    let mut auto = manual.try_into_auto()?;
    println!("Switched to automatic RTS.");

    // 3. Write as normal; the driver raises and drops RTS around the data.
    //    `auto.set_rts(..)` doesn't exist in this mode.
    let mut listener = SerialStream::open(
        SerialConfig::new(port_b.as_str()).with_read_timeout(Duration::from_secs(2)),
    )?;
    auto.write_all(b"POLL 1\n")?;
    let mut buf = [0; 7];
    listener.read_exact(&mut buf)?;
    print!("Other end received: {}", String::from_utf8_lossy(&buf));

    // 4. Take RTS back without closing the port. RTS starts low.
    let mut manual = auto.try_into_manual()?;
    manual.set_rts(true)?;
    println!("Back to manual RTS control.");

    Ok(())
}
