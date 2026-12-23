//! Example 17: Finding a Port by Its USB Details.
//! Run with: `cargo run --example 17_find_port -- DU0EM9P8` or `-- 0403:6015`
//!
//! This example finds a USB adapter by its serial number, or by its vendor
//! and product IDs, and opens it, whatever name the OS gave it this time.
//!
//! ## Note
//!
//! Port names change: an adapter can be COM7 today and COM9 after a move to
//! another USB socket, or `/dev/ttyUSB0` one boot and `/dev/ttyUSB1` the next.
//! A serial number stays with the adapter, so it's the best way to find one.
//!
//! Many cheap adapters (CH340 included) have no serial number, and two of the
//! same model share their IDs. For those, match on `location`, which stays the
//! same while each adapter stays in the same USB socket. Run `00_list_ports`
//! to see what your adapters report.
//!
//! ## PREREQUISITE
//!
//! A USB serial adapter. Pass its serial number, or its IDs as `VID:PID` in
//! hex, as the argument.

use serial_stream::blocking::SerialStream;
use serial_stream::{ErrorKind, PortInfo, PortKind, Result, available_ports};
use std::io;

fn main() -> Result<()> {
    let wanted = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "0403:6015".to_owned());

    // 1. Find the first port that matches.
    let port = available_ports()?
        .into_iter()
        .find(|port| matches(port, &wanted))
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("no port matches {wanted}")))?;
    println!("{wanted} is {}", port.name);

    // 2. Open it by the name we found.
    let _stream = SerialStream::open(port.name.as_str())?;
    println!("Opened {}", port.name);
    Ok(())
}

/// Whether `port` is a USB adapter with the serial number `wanted`, or with
/// the IDs `wanted` as `VID:PID` in hex, such as `0403:6015`.
fn matches(port: &PortInfo, wanted: &str) -> bool {
    let PortKind::Usb(usb) = &port.kind else {
        return false;
    };
    if usb.serial_number.as_deref() == Some(wanted) {
        return true;
    }
    match parse_ids(wanted) {
        Some((vid, pid)) => usb.vid == vid && usb.pid == pid,
        None => false,
    }
}

/// Reads `VID:PID` in hex, such as `0403:6015`.
fn parse_ids(text: &str) -> Option<(u16, u16)> {
    let (vid, pid) = text.split_once(':')?;
    let vid = u16::from_str_radix(vid, 16).ok()?;
    let pid = u16::from_str_radix(pid, 16).ok()?;
    Some((vid, pid))
}
