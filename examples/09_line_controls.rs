//! Example 09: Line Controls.
//! Run with: `cargo run --example 09_line_controls -- COM3 COM6`
//!
//! This example changes settings on an open port, drives the output lines on
//! port A and watches them arrive on port B, the way a serial gateway mirrors
//! a line. A cloned `LineControls` waits for changes on its own thread while
//! the main thread makes them.
//!
//! ## Note
//!
//! A line-change wait says "something may have changed", not what changed.
//! Compare `modem_status` with the last one you saw; some wake-ups show no
//! change at all.
//!
//! On a null-modem cable, A's DTR usually appears as DSR and CD on B, and A's
//! RTS as CTS.
//!
//! ## PREREQUISITE
//!
//! Two ports wired to each other: two USB serial adapters joined by a
//! null-modem cable, or a com0com virtual pair on Windows. Socat pairs on
//! Linux and macOS have no modem lines, so use real adapters there. Pass their
//! names as the two arguments (default `COM3` and `COM6`; on Linux and macOS,
//! paths such as `/dev/ttyUSB0` or `/dev/cu.usbserial-130`).

use serial_stream::blocking::SerialStream;
use serial_stream::{BaudRate, ErrorKind, Parity, Result};
use std::thread;
use std::time::Duration;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port_a = args.next().unwrap_or_else(|| "COM3".to_owned());
    let port_b = args.next().unwrap_or_else(|| "COM6".to_owned());

    let a = SerialStream::open(&port_a)?;
    let b = SerialStream::open(&port_b)?;

    // 1. Change settings without reopening, and read them back from the driver.
    let controls = a.line_controls();
    controls.set_baud_rate(BaudRate::B115200)?;
    controls.set_parity(Parity::Even)?;
    println!(
        "{port_a} is now {} baud, parity {}",
        controls.baud_rate()?,
        controls.parity()?
    );

    // 2. Watch port B's input lines from another thread with a cloned handle.
    let watcher = b.line_controls().clone();
    let watching = thread::spawn(move || -> Result<()> {
        let mut last = watcher.modem_status()?;
        println!("{port_b} starts with {last:?}");
        loop {
            match watcher.wait_line_change(Duration::from_secs(1)) {
                Ok(change) => {
                    if change.modem_status != last {
                        println!("{port_b} now sees {:?}", change.modem_status);
                        last = change.modem_status;
                    }
                    if change.break_received {
                        println!("{port_b} received a break");
                        return Ok(());
                    }
                }
                // No change for a second: the other thread has finished.
                Err(e) if e.kind() == ErrorKind::TimedOut => return Ok(()),
                Err(e) => return Err(e),
            }
        }
    });

    // 3. Drive port A's output lines and send a break.
    let pause = || thread::sleep(Duration::from_millis(300));
    pause();
    for (dtr, rts) in [(false, false), (true, false), (true, true), (false, false)] {
        println!("{port_a} sets DTR {dtr}, RTS {rts}");
        controls.set_dtr(dtr)?;
        controls.set_rts(rts)?;
        pause();
    }
    println!("{port_a} sends a break");
    controls.set_break(true)?;
    pause();
    controls.set_break(false)?;

    watching.join().expect("watcher thread panicked")?;
    Ok(())
}
