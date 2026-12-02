//! Example 00: Listing Ports.
//! Run with: `cargo run --example 00_list_ports`
//!
//! This example asks the OS which serial ports it knows about and prints each
//! one with the hardware details the OS reports. Use it to find the names to
//! pass to the other examples.
//!
//! ## Note
//!
//! Details are best effort. Virtual ports (com0com, for one) usually report
//! only a name. Adapters without a serial number, such as the CH340, can only
//! be told apart by `location`, which stays the same while each adapter stays
//! in the same USB socket.

use serial_stream::{PortKind, Result};

fn main() -> Result<()> {
    // 1. Ask the OS for its ports.
    let ports = serial_stream::available_ports()?;
    if ports.is_empty() {
        println!("No serial ports found.");
    }

    // 2. Print each one with whatever details it has.
    for port in &ports {
        println!("{}", port.name);
        if let Some(description) = &port.description {
            println!("    description:  {description}");
        }
        match &port.kind {
            PortKind::Usb(usb) => {
                println!("    USB:          {:04X}:{:04X}", usb.vid, usb.pid);
                let fields = [
                    ("serial number", &usb.serial_number),
                    ("manufacturer", &usb.manufacturer),
                    ("product", &usb.product),
                    ("location", &usb.location),
                ];
                for (label, value) in fields {
                    if let Some(value) = value {
                        println!("    {:<13} {value}", format!("{label}:"));
                    }
                }
                if let Some(interface) = usb.interface {
                    println!("    interface:    {interface}");
                }
            }
            PortKind::Bluetooth => println!("    Bluetooth"),
            PortKind::Pci => println!("    PCI"),
            _ => println!("    no hardware details"),
        }
    }

    Ok(())
}
