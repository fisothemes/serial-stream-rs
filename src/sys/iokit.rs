//! Port listing on macOS, from the IOKit registry.
//!
//! Every serial device is an `IOSerialBSDClient` entry, which names its
//! `/dev/cu.*` node. For a USB adapter, the entry sits below the adapter's
//! `IOUSBHostDevice` entry, which holds the vendor and product details.

use crate::{PortInfo, PortKind, UsbInfo};
use core_foundation_sys::base::{CFGetTypeID, CFRelease, CFTypeRef, kCFAllocatorDefault};
use core_foundation_sys::number::{
    CFNumberGetTypeID, CFNumberGetValue, CFNumberRef, kCFNumberSInt64Type,
};
use core_foundation_sys::string::{
    CFStringCreateWithCString, CFStringGetCString, CFStringGetTypeID, CFStringRef,
    kCFStringEncodingUTF8,
};
use io_kit_sys::keys::kIOServicePlane;
use io_kit_sys::types::{io_iterator_t, io_object_t};
use io_kit_sys::{
    IOIteratorNext, IOObjectConformsTo, IOObjectRelease, IORegistryEntryCreateCFProperty,
    IORegistryEntryGetChildIterator, IORegistryEntryGetParentEntry, IOServiceGetMatchingServices,
    IOServiceMatching,
};
use std::ffi::{CStr, c_char};
use std::io;

/// Lists the serial ports macOS currently knows about, as `/dev/cu.*` paths,
/// sorted so `usbserial-2` comes before `usbserial-10`.
///
/// The `cu` nodes are the ones to open: the matching `tty` nodes wait for
/// carrier detect before opening.
pub(crate) fn available_ports() -> io::Result<Vec<PortInfo>> {
    let mut ports = Vec::new();
    for client in Services::matching(c"IOSerialBSDClient")? {
        let Some(name) = string_property(&client, "IOCalloutDevice") else {
            continue;
        };
        let mut port = PortInfo::new(name);
        if let Some(usb) = usb_device(&client) {
            let info = usb_info(&usb, &client);
            port.description = info.product.clone();
            port.kind = PortKind::Usb(info);
        }
        ports.push(port);
    }
    crate::sys::sort_ports(&mut ports);
    Ok(ports)
}

/// The adapter's details. `client` is the serial device below it, for the
/// interface number.
fn usb_info(usb: &Object, client: &Object) -> UsbInfo {
    UsbInfo {
        vid: number_property(usb, "idVendor").unwrap_or(0) as u16,
        pid: number_property(usb, "idProduct").unwrap_or(0) as u16,
        serial_number: string_property(usb, "USB Serial Number"),
        manufacturer: string_property(usb, "USB Vendor Name"),
        product: string_property(usb, "USB Product Name"),
        // The adapter's place in the USB tree; macOS also uses it to name the
        // device, as in `usbserial-130` for 0x00130000.
        location: number_property(usb, "locationID").map(|id| format!("0x{id:08x}")),
        // Like Windows, only name the interface when there is more than one.
        interface: (interface_count(usb) > 1)
            .then(|| interface_number(client))
            .flatten(),
    }
}

/// The USB device above `entry`, if there is one.
fn usb_device(entry: &Object) -> Option<Object> {
    let mut current = entry.parent()?;
    loop {
        if current.conforms_to(c"IOUSBHostDevice") || current.conforms_to(c"IOUSBDevice") {
            return Some(current);
        }
        current = current.parent()?;
    }
}

/// The number of the USB interface `client` belongs to.
fn interface_number(client: &Object) -> Option<u8> {
    let mut current = client.parent()?;
    loop {
        if current.conforms_to(c"IOUSBHostInterface") {
            return number_property(&current, "bInterfaceNumber").map(|n| n as u8);
        }
        current = current.parent()?;
    }
}

fn interface_count(usb: &Object) -> usize {
    let mut children: io_iterator_t = 0;
    // SAFETY: `usb` is a live registry entry and `children` a valid out pointer.
    let ret = unsafe { IORegistryEntryGetChildIterator(usb.0, kIOServicePlane, &mut children) };
    if ret != 0 {
        return 0;
    }
    Services(children)
        .filter(|child| child.conforms_to(c"IOUSBHostInterface"))
        .count()
}

/// An IOKit object, released when dropped. Only wrap a live object: build it
/// with `then(|| …)`, never `then_some`, which builds it before the check.
struct Object(io_object_t);

impl Object {
    fn parent(&self) -> Option<Object> {
        let mut parent: io_object_t = 0;
        // SAFETY: `self.0` is a live registry entry and `parent` a valid out pointer.
        let ret = unsafe { IORegistryEntryGetParentEntry(self.0, kIOServicePlane, &mut parent) };
        (ret == 0 && parent != 0).then(|| Object(parent))
    }

    fn conforms_to(&self, class: &CStr) -> bool {
        // SAFETY: `self.0` is live and `class` is a valid C string.
        unsafe { IOObjectConformsTo(self.0, class.as_ptr()) != 0 }
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns one reference to the object.
        unsafe { IOObjectRelease(self.0) };
    }
}

/// An IOKit iterator, yielding each object it holds.
struct Services(io_iterator_t);

impl Services {
    fn matching(class: &CStr) -> io::Result<Self> {
        let mut iterator: io_iterator_t = 0;
        // SAFETY: `class` is a valid C string. `IOServiceGetMatchingServices`
        // takes ownership of the matching dictionary, even on failure. Port 0
        // is the default main port.
        let ret = unsafe {
            IOServiceGetMatchingServices(0, IOServiceMatching(class.as_ptr()), &mut iterator)
        };
        if ret != 0 {
            return Err(io::Error::other(format!(
                "IOKit couldn't list serial devices ({ret:#x})"
            )));
        }
        Ok(Self(iterator))
    }
}

impl Iterator for Services {
    type Item = Object;

    fn next(&mut self) -> Option<Object> {
        // SAFETY: `self.0` is a live iterator.
        let object = unsafe { IOIteratorNext(self.0) };
        (object != 0).then(|| Object(object))
    }
}

impl Drop for Services {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns one reference to the iterator.
        unsafe { IOObjectRelease(self.0) };
    }
}

/// A Core Foundation value, released when dropped. Never wrap null:
/// `CFRelease(NULL)` stops the program.
struct Cf(CFTypeRef);

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns one reference to the value.
        unsafe { CFRelease(self.0) };
    }
}

fn property(entry: &Object, key: &str) -> Option<Cf> {
    let key = cf_string(key)?;
    // SAFETY: `entry` is live and `key` a valid CFString.
    let value = unsafe {
        IORegistryEntryCreateCFProperty(entry.0, key.0 as CFStringRef, kCFAllocatorDefault, 0)
    };
    (!value.is_null()).then(|| Cf(value))
}

fn string_property(entry: &Object, key: &str) -> Option<String> {
    let value = property(entry, key)?;
    // SAFETY: `value` is a live CF value.
    if unsafe { CFGetTypeID(value.0) != CFStringGetTypeID() } {
        return None;
    }
    let mut buf = [0 as c_char; 512];
    // SAFETY: `value` is a CFString and `buf` is valid for its length.
    let ok = unsafe {
        CFStringGetCString(
            value.0 as CFStringRef,
            buf.as_mut_ptr(),
            buf.len() as _,
            kCFStringEncodingUTF8,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: `CFStringGetCString` wrote a NUL-terminated string into `buf`.
    let text = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn number_property(entry: &Object, key: &str) -> Option<i64> {
    let value = property(entry, key)?;
    // SAFETY: `value` is a live CF value.
    if unsafe { CFGetTypeID(value.0) != CFNumberGetTypeID() } {
        return None;
    }
    let mut number: i64 = 0;
    // SAFETY: `value` is a CFNumber and `number` holds a 64-bit integer.
    let ok = unsafe {
        CFNumberGetValue(
            value.0 as CFNumberRef,
            kCFNumberSInt64Type,
            (&mut number as *mut i64).cast(),
        )
    };
    ok.then_some(number)
}

fn cf_string(text: &str) -> Option<Cf> {
    let text = std::ffi::CString::new(text).ok()?;
    // SAFETY: `text` is a valid C string.
    let string = unsafe {
        CFStringCreateWithCString(kCFAllocatorDefault, text.as_ptr(), kCFStringEncodingUTF8)
    };
    (!string.is_null()).then(|| Cf(string as CFTypeRef))
}
