/// A serial port the OS knows about, as returned by [`available_ports`](crate::available_ports).
///
/// Every field except `name` is best effort: drivers report different
/// amounts of detail, and virtual ports usually report none.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct PortInfo {
    /// The name to open, such as `"COM3"`, `"/dev/ttyUSB0"` or
    /// `"/dev/cu.usbserial-130"`.
    pub name: String,
    /// A human-readable name, such as `"USB-SERIAL CH340 (COM3)"`.
    pub description: Option<String>,
    /// What kind of hardware the port is on.
    pub kind: PortKind,
}

/// What kind of hardware a port is on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum PortKind {
    /// A USB adapter.
    Usb(UsbInfo),
    /// A Bluetooth serial link.
    Bluetooth,
    /// A PCI or PCIe serial card.
    Pci,
    /// Anything else: on-board ports, virtual ports, and ports the OS gives no details for.
    Unknown,
}

/// Details of a USB serial adapter.
///
/// Two adapters of the same model usually share `vid` and `pid`. Many cheap
/// ones (CH340 included) have no `serial_number`, so the only way to tell them
/// apart is `location`, which stays the same as long as each adapter stays in
/// the same USB socket.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct UsbInfo {
    /// USB vendor ID, such as `0x1A86` for WCH.
    pub vid: u16,
    /// USB product ID, such as `0x7523` for the CH340.
    pub pid: u16,
    /// The adapter's serial number, if it has one.
    pub serial_number: Option<String>,
    /// The manufacturer, as the OS reports it. On Windows this comes from the
    /// driver, so it can differ from the USB descriptor (`"wch.cn"` for a CH340).
    pub manufacturer: Option<String>,
    /// The product name from the USB descriptor, such as `"USB Serial"`.
    pub product: Option<String>,
    /// Where the adapter is plugged in. Opaque, but stable for a given USB
    /// socket. On Linux it's the adapter's place in the USB tree, such as
    /// `"2-2.1"`; on macOS, its location ID, such as `"0x00130000"`.
    pub location: Option<String>,
    /// The interface number on adapters with several ports, such as dual FTDI chips.
    pub interface: Option<u8>,
}

impl PortInfo {
    // Built by the Windows, Linux and macOS backends.
    #[cfg_attr(
        not(any(windows, target_os = "linux", target_os = "macos")),
        allow(dead_code)
    )]
    pub(crate) fn new(name: String) -> Self {
        Self {
            name,
            description: None,
            kind: PortKind::Unknown,
        }
    }

    /// The USB details, if this is a USB adapter.
    pub fn usb(&self) -> Option<&UsbInfo> {
        match &self.kind {
            PortKind::Usb(usb) => Some(usb),
            _ => None,
        }
    }
}
