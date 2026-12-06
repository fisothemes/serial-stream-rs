//! Port listing on Linux, from sysfs.
//!
//! Every tty the kernel knows about has an entry in `/sys/class/tty`. Serial
//! ports are the ones with a device behind them; consoles and pseudo-terminals
//! have none. A PC also has placeholder `ttyS` ports with no UART behind them;
//! the kernel reports their type as 0, so they're skipped.

use crate::{PortInfo, PortKind, UsbInfo};
use std::fs;
use std::io;
use std::path::Path;

/// Lists the serial ports Linux currently knows about, sorted so
/// `/dev/ttyUSB2` comes before `/dev/ttyUSB10`.
pub(crate) fn available_ports() -> io::Result<Vec<PortInfo>> {
    ports_in(Path::new("/sys"))
}

/// The same, reading sysfs from `sys`, so tests can use a fake tree.
fn ports_in(sys: &Path) -> io::Result<Vec<PortInfo>> {
    let mut ports = Vec::new();
    for entry in fs::read_dir(sys.join("class/tty"))? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if let Some(port) = port_info(&entry.path(), &name) {
            ports.push(port);
        }
    }
    ports.sort_by(|a, b| natural_key(&a.name).cmp(&natural_key(&b.name)));
    Ok(ports)
}

/// Details of the tty at `tty`, or `None` if it isn't a serial port.
fn port_info(tty: &Path, name: &str) -> Option<PortInfo> {
    let mut port = PortInfo::new(format!("/dev/{name}"));

    // Bluetooth serial links have no device entry, so check them by name.
    if name.starts_with("rfcomm") {
        port.kind = PortKind::Bluetooth;
        return Some(port);
    }

    let device = fs::canonicalize(tty.join("device")).ok()?;
    if read(&tty.join("type")).as_deref() == Some("0") {
        return None;
    }

    if let Some(usb) = usb_info(&device) {
        port.description = usb.product.clone();
        port.kind = PortKind::Usb(usb);
    } else if subsystem(&device).as_deref() == Some("pci") {
        port.kind = PortKind::Pci;
    }
    Some(port)
}

/// The USB details, if `device` sits on a USB adapter.
fn usb_info(device: &Path) -> Option<UsbInfo> {
    // The nearest folder with a vendor ID is the adapter; the folders between
    // it and the tty include the USB interface the port belongs to.
    let usb = device
        .ancestors()
        .find(|dir| dir.join("idVendor").is_file())?;
    let interface_count = read(&usb.join("bNumInterfaces")).and_then(|n| n.parse::<u8>().ok());
    let interface = device
        .ancestors()
        .take_while(|dir| *dir != usb)
        .find_map(|dir| read(&dir.join("bInterfaceNumber")))
        .and_then(|n| u8::from_str_radix(&n, 16).ok())
        // Like Windows, only name the interface when there is more than one.
        .filter(|_| interface_count.is_some_and(|count| count > 1));

    Some(UsbInfo {
        vid: hex(&usb.join("idVendor"))?,
        pid: hex(&usb.join("idProduct"))?,
        serial_number: read(&usb.join("serial")),
        manufacturer: read(&usb.join("manufacturer")),
        product: read(&usb.join("product")),
        // The adapter's place in the USB tree, such as `2-2.1`.
        location: usb.file_name().and_then(|n| n.to_str()).map(str::to_owned),
        interface,
    })
}

/// The bus a device sits on, such as `pci` or `pnp`.
fn subsystem(device: &Path) -> Option<String> {
    let link = fs::read_link(device.join("subsystem")).ok()?;
    link.file_name()?.to_str().map(str::to_owned)
}

/// A sysfs attribute, trimmed. `None` if it's missing or empty.
fn read(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn hex(path: &Path) -> Option<u16> {
    u16::from_str_radix(&read(path)?, 16).ok()
}

/// Sorts by name, then by the number at the end, so `ttyUSB2` comes before
/// `ttyUSB10`.
fn natural_key(name: &str) -> (&str, u64) {
    let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (prefix, name[prefix.len()..].parse().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    /// A fake `/sys` in a temporary folder, removed when dropped.
    struct FakeSys(PathBuf);

    impl FakeSys {
        fn new(test: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("serial-stream-sysfs-{}-{test}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("class/tty")).unwrap();
            fs::create_dir_all(root.join("bus/pci")).unwrap();
            fs::create_dir_all(root.join("bus/pnp")).unwrap();
            Self(root)
        }

        /// Writes the attributes into the folder at `dir`, creating it.
        fn device(&self, dir: &str, attributes: &[(&str, &str)]) -> &Self {
            let dir = self.0.join(dir);
            fs::create_dir_all(&dir).unwrap();
            for (name, value) in attributes {
                fs::write(dir.join(name), format!("{value}\n")).unwrap();
            }
            self
        }

        /// Puts the device at `dir` on a bus.
        fn on_bus(&self, dir: &str, bus: &str) -> &Self {
            symlink(
                self.0.join("bus").join(bus),
                self.0.join(dir).join("subsystem"),
            )
            .unwrap();
            self
        }

        /// Adds `/sys/class/tty/<name>`, pointing at `device` if given.
        fn tty(&self, name: &str, device: Option<&str>, uart_type: Option<&str>) -> &Self {
            let tty = self.0.join("class/tty").join(name);
            fs::create_dir_all(&tty).unwrap();
            if let Some(device) = device {
                symlink(self.0.join(device), tty.join("device")).unwrap();
            }
            if let Some(uart_type) = uart_type {
                fs::write(tty.join("type"), format!("{uart_type}\n")).unwrap();
            }
            self
        }

        fn ports(&self) -> Vec<PortInfo> {
            ports_in(&self.0).unwrap()
        }
    }

    impl Drop for FakeSys {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn add_ch340(sys: &FakeSys, location: &str, tty: &str) {
        let usb = format!("devices/pci0000:00/0000:02:00.0/usb2/2-2/{location}");
        let interface = format!("{usb}/{location}:1.0");
        let port = format!("{interface}/{tty}");
        sys.device(
            &usb,
            &[
                ("idVendor", "1a86"),
                ("idProduct", "7523"),
                ("product", "USB2.0-Ser!"),
                ("bNumInterfaces", " 1"),
            ],
        )
        .device(&interface, &[("bInterfaceNumber", "00")])
        .device(&port, &[])
        .tty(tty, Some(&port), None);
    }

    #[test]
    fn ch340_without_serial_number() {
        let sys = FakeSys::new("ch340");
        add_ch340(&sys, "2-2.1", "ttyUSB0");

        let ports = sys.ports();
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0].name, "/dev/ttyUSB0");
        assert_eq!(ports[0].description.as_deref(), Some("USB2.0-Ser!"));
        let usb = ports[0].usb().unwrap();
        assert_eq!((usb.vid, usb.pid), (0x1A86, 0x7523));
        assert_eq!(usb.serial_number, None);
        assert_eq!(usb.manufacturer, None);
        assert_eq!(usb.location.as_deref(), Some("2-2.1"));
        // A single-interface adapter doesn't name its interface.
        assert_eq!(usb.interface, None);
    }

    #[test]
    fn dual_port_adapter_names_its_interfaces() {
        let sys = FakeSys::new("dual");
        let usb = "devices/pci0000:00/0000:02:00.0/usb2/2-1";
        sys.device(
            usb,
            &[
                ("idVendor", "0403"),
                ("idProduct", "6010"),
                ("serial", "FT12AB34"),
                ("manufacturer", "FTDI"),
                ("product", "Dual RS232-HS"),
                ("bNumInterfaces", " 2"),
            ],
        );
        for (number, interface, tty) in [("00", "2-1:1.0", "ttyUSB0"), ("01", "2-1:1.1", "ttyUSB1")]
        {
            let interface = format!("{usb}/{interface}");
            let port = format!("{interface}/{tty}");
            sys.device(&interface, &[("bInterfaceNumber", number)])
                .device(&port, &[])
                .tty(tty, Some(&port), None);
        }

        let ports = sys.ports();
        let interfaces: Vec<_> = ports.iter().map(|p| p.usb().unwrap().interface).collect();
        assert_eq!(interfaces, [Some(0), Some(1)]);
        let usb = ports[1].usb().unwrap();
        assert_eq!(usb.serial_number.as_deref(), Some("FT12AB34"));
        assert_eq!(usb.manufacturer.as_deref(), Some("FTDI"));
    }

    #[test]
    fn skips_consoles_and_empty_uart_slots() {
        let sys = FakeSys::new("skips");
        sys.device("devices/platform/serial8250", &[])
            .device("devices/pnp0/00:05", &[])
            .on_bus("devices/pnp0/00:05", "pnp")
            // A console: no device behind it.
            .tty("tty0", None, None)
            // A real on-board UART.
            .tty("ttyS0", Some("devices/pnp0/00:05"), Some("4"))
            // A placeholder with no UART behind it.
            .tty("ttyS1", Some("devices/platform/serial8250"), Some("0"));

        let ports = sys.ports();
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0].name, "/dev/ttyS0");
        assert_eq!(ports[0].kind, PortKind::Unknown);
    }

    #[test]
    fn pci_card_and_bluetooth() {
        let sys = FakeSys::new("kinds");
        sys.device("devices/pci0000:00/0000:00:16.3", &[])
            .on_bus("devices/pci0000:00/0000:00:16.3", "pci")
            .tty("ttyS4", Some("devices/pci0000:00/0000:00:16.3"), Some("4"))
            .tty("rfcomm0", None, None);

        let ports = sys.ports();
        let kinds: Vec<_> = ports.iter().map(|p| (p.name.as_str(), &p.kind)).collect();
        assert_eq!(
            kinds,
            [
                ("/dev/rfcomm0", &PortKind::Bluetooth),
                ("/dev/ttyS4", &PortKind::Pci),
            ]
        );
    }

    #[test]
    fn sorted_by_number() {
        let sys = FakeSys::new("sorted");
        for (location, tty) in [("2-3", "ttyUSB10"), ("2-1", "ttyUSB2"), ("2-2", "ttyUSB0")] {
            add_ch340(&sys, location, tty);
        }
        let names: Vec<_> = sys.ports().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["/dev/ttyUSB0", "/dev/ttyUSB2", "/dev/ttyUSB10"]);
    }
}
