//! Parses Windows device instance IDs, such as
//! `USB\VID_1A86&PID_7523\5&2A1F3C&0&2`.
//!
//! Plain string handling, kept out of the Windows module so its tests run on
//! every platform.

/// What a device instance ID says about the hardware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeviceId {
    Usb {
        vid: u16,
        pid: u16,
        /// `None` when Windows made the ID up because the device has no serial.
        serial_number: Option<String>,
        /// Set on one interface of a composite device (`&MI_01`). Its serial
        /// number is on the parent device's ID.
        interface: Option<u8>,
    },
    Bluetooth,
    Pci,
    Unknown,
}

pub(crate) fn parse(id: &str) -> DeviceId {
    let mut parts = id.split('\\');
    let bus = parts.next().unwrap_or_default().to_ascii_uppercase();
    let hardware = parts.next().unwrap_or_default();
    let instance = parts.next().unwrap_or_default();

    match bus.as_str() {
        // `USB\VID_1A86&PID_7523&MI_00\<serial or generated id>`
        "USB" => parse_usb(hardware, '&', usb_serial(instance)),
        // FTDI's own driver: `FTDIBUS\VID_0403+PID_6001+A50285BIA\0000`
        "FTDIBUS" => {
            let mut fields = hardware.split('+');
            let ids = [fields.next(), fields.next()]
                .map(Option::unwrap_or_default)
                .join("&");
            let serial = fields.next().filter(|s| !s.is_empty()).map(str::to_owned);
            parse_usb(&ids, '&', serial)
        }
        "BTHENUM" | "BTHMODEM" => DeviceId::Bluetooth,
        "PCI" => DeviceId::Pci,
        _ => DeviceId::Unknown,
    }
}

/// Reads `VID_xxxx`, `PID_xxxx` and `MI_xx` fields separated by `separator`.
fn parse_usb(hardware: &str, separator: char, serial_number: Option<String>) -> DeviceId {
    let (mut vid, mut pid, mut interface) = (None, None, None);
    for field in hardware.split(separator) {
        let upper = field.to_ascii_uppercase();
        if let Some(hex) = upper.strip_prefix("VID_") {
            vid = u16::from_str_radix(hex, 16).ok();
        } else if let Some(hex) = upper.strip_prefix("PID_") {
            pid = u16::from_str_radix(hex, 16).ok();
        } else if let Some(hex) = upper.strip_prefix("MI_") {
            interface = u8::from_str_radix(hex, 16).ok();
        }
    }
    match (vid, pid) {
        (Some(vid), Some(pid)) => DeviceId::Usb {
            vid,
            pid,
            serial_number,
            interface,
        },
        _ => DeviceId::Unknown,
    }
}

/// The last part of a USB instance ID is the device's serial number, unless
/// the device has none. Windows then generates one, and generated IDs always
/// contain `&`.
pub(crate) fn usb_serial(instance: &str) -> Option<String> {
    (!instance.is_empty() && !instance.contains('&')).then(|| instance.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usb(vid: u16, pid: u16, serial: Option<&str>, interface: Option<u8>) -> DeviceId {
        DeviceId::Usb {
            vid,
            pid,
            serial_number: serial.map(str::to_owned),
            interface,
        }
    }

    #[test]
    fn ch340_without_serial() {
        assert_eq!(
            parse(r"USB\VID_1A86&PID_7523\5&2A1F3C&0&2"),
            usb(0x1A86, 0x7523, None, None)
        );
    }

    #[test]
    fn usb_with_serial() {
        assert_eq!(
            parse(r"USB\VID_10C4&PID_EA60\0001A2B3"),
            usb(0x10C4, 0xEA60, Some("0001A2B3"), None)
        );
    }

    #[test]
    fn composite_interface() {
        assert_eq!(
            parse(r"USB\VID_2341&PID_8036&MI_00\6&1F2E3D4C&0&0000"),
            usb(0x2341, 0x8036, None, Some(0))
        );
    }

    #[test]
    fn ftdi_driver() {
        assert_eq!(
            parse(r"FTDIBUS\VID_0403+PID_6001+A50285BIA\0000"),
            usb(0x0403, 0x6001, Some("A50285BIA"), None)
        );
    }

    #[test]
    fn lowercase_ids() {
        assert_eq!(
            parse(r"usb\vid_1a86&pid_7523\5&1&2"),
            usb(0x1A86, 0x7523, None, None)
        );
    }

    #[test]
    fn other_buses() {
        assert_eq!(
            parse(r"BTHENUM\{00001101-0000-1000-8000-00805F9B34FB}_LOCALMFG&0002\7&1"),
            DeviceId::Bluetooth
        );
        assert_eq!(parse(r"PCI\VEN_1415&DEV_C158\4&1"), DeviceId::Pci);
        assert_eq!(parse(r"ACPI\PNP0501\0"), DeviceId::Unknown);
        assert_eq!(parse(r"COM0COM\PORT\CNCA0"), DeviceId::Unknown);
        assert_eq!(parse(""), DeviceId::Unknown);
    }
}
