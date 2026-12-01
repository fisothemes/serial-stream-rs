//! Example 00: Listing Ports.
//! Run with: `cargo run --example 00_list_ports`
//!
//! This example asks the OS which serial ports it knows about and prints their
//! names. Use it to find the names to pass to the other examples.
//!
//! ## Note
//!
//! On Windows the list comes from the registry, so it includes ports that exist
//! but are in use by another program.

use serial_stream::blocking::SerialStream;
use serial_stream::{Port, Result};

fn main() -> Result<()> {
    // 1. Ask the OS for its ports. The binding picks the element type.
    let ports: Vec<Port<String>> = SerialStream::available_ports()?.collect();

    // 2. Print them.
    if ports.is_empty() {
        println!("No serial ports found.");
    }
    for port in &ports {
        println!("Found port: {port}");
    }

    Ok(())
}
