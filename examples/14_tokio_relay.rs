//! Example 14: A Transparent Relay (Serial Gateway).
//! Run with: `cargo run --example 14_tokio_relay --features tokio -- COM5 COM3`
//!
//! This example sits between an application and a device, like a serial
//! gateway. The application talks to one end of a virtual port pair; the
//! relay holds the other end and the physical port, and:
//!
//! - copies bytes in both directions as soon as they arrive, and gives up on
//!   any that nobody takes within a few seconds,
//! - taps a copy of each direction for logging, without ever slowing the relay,
//! - mirrors the control lines both ways: each side's DTR, RTS and breaks.
//!
//! ## Note
//!
//! Baud rate and framing don't cross a virtual port pair, so both ports here
//! use one fixed config. A real gateway takes them from its per-device settings.
//!
//! On a null-modem link, the other side's DTR arrives as our DSR and its RTS as
//! our CTS. Mirroring a line means "when our input changes, set the matching
//! output on the other port". CD and RI have no output to drive, so they can't
//! be passed on. The length of a break isn't reported either, so breaks are
//! repeated with a fixed length.
//!
//! A write waits while nothing takes the data. On com0com that happens when
//! the application hasn't opened its end, so each relayed write has a timeout:
//! the relay gives up on data nobody takes, with a warning, instead of
//! stalling. Data already handed to the driver may still arrive once the
//! application opens its end.
//!
//! Stop with Ctrl+C. For surviving an unplugged adapter, see `07_reconnect`.
//!
//! ## PREREQUISITE
//!
//! Three ports: a virtual pair (com0com: COM4 and COM5) and a physical port
//! (COM3), with a device on the physical port. Your application, or a terminal
//! such as PuTTY, opens COM4. Pass the gateway's end of the virtual pair and
//! the physical port as the two arguments (default `COM5` and `COM3`).
//!
//! With the two CH340 adapters joined by a null modem, open COM6 in a second
//! terminal to play the device.

use serial_stream::tokio::{
    AsyncReadExt, AsyncWriteExt, LineControls, ReadHalf, SerialStream, WriteHalf,
};
use serial_stream::{BaudRate, Result};
use std::time::Duration;
use tokio::sync::mpsc;

/// The device's line speed. A real gateway reads this from its settings.
const BAUD_RATE: BaudRate = BaudRate::B9600;

/// How long a repeated break lasts. Windows doesn't report the original's
/// length; DMX512 and LIN need well under this.
const BREAK_LENGTH: Duration = Duration::from_millis(50);

/// How long a relayed write may wait before the relay gives up on it.
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

/// One chunk of relayed bytes, copied for the tap.
struct Tapped {
    direction: &'static str,
    bytes: Vec<u8>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let app_port = args.next().unwrap_or_else(|| "COM5".to_owned());
    let device_port = args.next().unwrap_or_else(|| "COM3".to_owned());

    // 1. Open both ports with the device's settings.
    let app = SerialStream::open((&app_port, BAUD_RATE))?;
    let device = SerialStream::open((&device_port, BAUD_RATE))?;
    println!("Relaying {app_port} <-> {device_port}. Ctrl+C to stop.");

    // 2. Keep a handle to each port's lines, then split both for the relay.
    let app_lines = app.line_controls().clone();
    let device_lines = device.line_controls().clone();
    let (from_app, to_app) = app.try_split()?;
    let (from_device, to_device) = device.try_split()?;

    // 3. The tap gets copies through a bounded channel. If it falls behind,
    //    copies are dropped; the relay never waits for it.
    let (tap, tapped) = mpsc::channel(256);

    // 4. Run everything until one part fails or Ctrl+C.
    tokio::select! {
        result = relay("app -> device", from_app, to_device, tap.clone()) => result?,
        result = relay("device -> app", from_device, to_app, tap) => result?,
        result = mirror("app", &app_lines, "device", &device_lines) => result?,
        result = mirror("device", &device_lines, "app", &app_lines) => result?,
        () = print_tap(tapped) => {}
        _ = tokio::signal::ctrl_c() => println!("Stopping."),
    }
    Ok(())
}

/// Copies bytes from one port to the other as soon as they arrive.
async fn relay(
    direction: &'static str,
    mut from: ReadHalf,
    mut to: WriteHalf,
    tap: mpsc::Sender<Tapped>,
) -> Result<()> {
    let mut buf = [0; 1024];
    loop {
        // A read returns whatever has arrived, so nothing waits for a full buffer.
        let n = from.read(&mut buf).await?;
        let write = async {
            to.write_all(&buf[..n]).await?;
            to.flush().await
        };
        // If nobody takes the data, give up on it and keep relaying.
        match tokio::time::timeout(WRITE_TIMEOUT, write).await {
            Ok(written) => written?,
            Err(_) => {
                println!("[{direction}] nobody took {n} bytes within {WRITE_TIMEOUT:?}; skipped");
                continue;
            }
        }

        // `try_send` never waits: a full channel just loses this copy.
        let _ = tap.try_send(Tapped {
            direction,
            bytes: buf[..n].to_vec(),
        });
    }
}

/// Repeats one side's control lines on the other side.
///
/// `from` sees the other end's DTR as DSR and its RTS as CTS, so those are
/// copied to `to`'s DTR and RTS, and breaks are repeated on `to`.
async fn mirror(
    from_name: &str,
    from: &LineControls,
    to_name: &str,
    to: &LineControls,
) -> Result<()> {
    let mut last = from.modem_status()?;
    to.set_dtr(last.dsr)?;
    to.set_rts(last.cts)?;

    loop {
        let change = from.wait_line_change().await?;
        let now = change.modem_status;
        if now.dsr != last.dsr {
            println!("[lines] {from_name} DTR {} -> {to_name}", on_off(now.dsr));
            to.set_dtr(now.dsr)?;
        }
        if now.cts != last.cts {
            println!("[lines] {from_name} RTS {} -> {to_name}", on_off(now.cts));
            to.set_rts(now.cts)?;
        }
        if change.break_received {
            println!("[lines] {from_name} break -> {to_name}");
            to.set_break(true)?;
            tokio::time::sleep(BREAK_LENGTH).await;
            to.set_break(false)?;
        }
        last = now;
    }
}

/// The protocol engine's place. Here it just prints what went past.
async fn print_tap(mut tapped: mpsc::Receiver<Tapped>) {
    while let Some(Tapped { direction, bytes }) = tapped.recv().await {
        println!("[{direction}] {:?}", String::from_utf8_lossy(&bytes));
    }
}

fn on_off(level: bool) -> &'static str {
    if level { "on" } else { "off" }
}
