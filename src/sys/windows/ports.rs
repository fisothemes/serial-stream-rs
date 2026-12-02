//! Port discovery.
//!
//! The `SERIALCOMM` registry key decides which ports exist: every serial
//! driver, virtual ones included, registers there. SetupAPI then adds what it
//! knows about each port's hardware. Some virtual drivers (com0com, for one)
//! skip the device classes SetupAPI searches, so they stay as plain names.

use crate::sys::device_id::{self, DeviceId};
use crate::{PortInfo, PortKind, UsbInfo};
use std::collections::HashMap;
use std::io;
use std::ptr;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_IDW, CM_Get_Parent, CR_SUCCESS, DICS_FLAG_GLOBAL, DIGCF_PRESENT, DIREG_DEV,
    GUID_DEVCLASS_MODEM, GUID_DEVCLASS_PORTS, HDEVINFO, SETUP_DI_REGISTRY_PROPERTY,
    SP_DEVINFO_DATA, SPDRP_FRIENDLYNAME, SPDRP_LOCATION_PATHS, SPDRP_MFG,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, SetupDiGetDeviceRegistryPropertyW,
    SetupDiOpenDevRegKey,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPROP_TYPE_STRING,
};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    RegQueryValueExW,
};
use windows_sys::core::GUID;
use windows_sys::w;

/// Longest string we read from the registry or SetupAPI, in UTF-16 units.
/// Longer values are skipped.
const MAX_LEN: usize = 512;

/// Lists the serial ports Windows currently knows about, sorted so `COM2`
/// comes before `COM10`.
pub(crate) fn available_ports() -> io::Result<Vec<PortInfo>> {
    let mut details = hardware_details();
    let mut ports: Vec<PortInfo> = registry_port_names()?
        .into_iter()
        .map(|name| {
            details
                .remove(&name.to_ascii_uppercase())
                .unwrap_or_else(|| PortInfo::new(name))
        })
        .collect();

    ports.sort_by_key(|port| com_number(&port.name));
    Ok(ports)
}

/// Sorts `COM2` before `COM10`. Non-`COM` names go last.
fn com_number(port: &str) -> (u32, String) {
    let number = port.strip_prefix("COM").and_then(|n| n.parse().ok());
    (number.unwrap_or(u32::MAX), port.to_owned())
}

/// The names in `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM`.
fn registry_port_names() -> io::Result<Vec<String>> {
    let key = match RegKey::open(w!("HARDWARE\\DEVICEMAP\\SERIALCOMM")) {
        Ok(key) => key,
        // The key only exists once a serial port has been present.
        Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };

    let mut names = Vec::new();
    let mut value_name = [0u16; MAX_LEN];
    let mut data = [0u16; MAX_LEN];

    for index in 0.. {
        let mut name_len = value_name.len() as u32;
        let mut data_bytes = size_of_val(&data) as u32;
        let mut kind = 0;

        // SAFETY: every pointer refers to a live local, and the lengths match their buffers.
        let status = unsafe {
            RegEnumValueW(
                key.0,
                index,
                value_name.as_mut_ptr(),
                &mut name_len,
                ptr::null(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut data_bytes,
            )
        };

        match status {
            0 if kind == REG_SZ => {
                if let Some(name) = from_wide(&data[..data_bytes as usize / 2]) {
                    names.push(name);
                }
            }
            0 | ERROR_MORE_DATA => continue,
            ERROR_NO_MORE_ITEMS => break,
            err => return Err(io::Error::from_raw_os_error(err as i32)),
        }
    }
    Ok(names)
}

/// Hardware details for every port SetupAPI can find, keyed by upper-case port name.
///
/// Best effort: a failure here only means fewer details, never a failed listing.
fn hardware_details() -> HashMap<String, PortInfo> {
    let mut details = HashMap::new();
    for class in [GUID_DEVCLASS_PORTS, GUID_DEVCLASS_MODEM] {
        let Some(set) = DeviceSet::of_class(&class) else {
            continue;
        };
        for device in set.devices() {
            if let Some(info) = set.port_info(&device) {
                details.insert(info.name.to_ascii_uppercase(), info);
            }
        }
    }
    details
}

/// A SetupAPI device information set, destroyed on drop.
struct DeviceSet(HDEVINFO);

impl DeviceSet {
    fn of_class(class: &GUID) -> Option<Self> {
        // SAFETY: `class` is a valid GUID; null enumerator and window are allowed.
        let set =
            unsafe { SetupDiGetClassDevsW(class, ptr::null(), ptr::null_mut(), DIGCF_PRESENT) };
        (set != INVALID_HANDLE_VALUE as HDEVINFO).then_some(Self(set))
    }

    fn devices(&self) -> impl Iterator<Item = SP_DEVINFO_DATA> + '_ {
        (0..).map_while(move |index| {
            // SAFETY: an all-zero SP_DEVINFO_DATA is valid once `cbSize` is set.
            let mut device: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            device.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            // SAFETY: `self.0` is a live set and `device` has `cbSize` set.
            let found = unsafe { SetupDiEnumDeviceInfo(self.0, index, &mut device) } != 0;
            found.then_some(device)
        })
    }

    fn port_info(&self, device: &SP_DEVINFO_DATA) -> Option<PortInfo> {
        let name = self.port_name(device)?;
        let id = self.instance_id(device).map(|id| device_id::parse(&id));

        let kind = match id {
            Some(DeviceId::Usb {
                vid,
                pid,
                serial_number,
                interface,
            }) => {
                // On a composite device, the serial number is on the parent's ID.
                let serial_number = match interface {
                    Some(_) => parent_instance_id(device.DevInst).and_then(|parent| {
                        device_id::usb_serial(parent.rsplit('\\').next().unwrap_or_default())
                    }),
                    None => serial_number,
                };
                PortKind::Usb(UsbInfo {
                    vid,
                    pid,
                    serial_number,
                    manufacturer: self.registry_string(device, SPDRP_MFG),
                    product: self.bus_reported_description(device),
                    location: self.registry_string(device, SPDRP_LOCATION_PATHS),
                    interface,
                })
            }
            Some(DeviceId::Bluetooth) => PortKind::Bluetooth,
            Some(DeviceId::Pci) => PortKind::Pci,
            Some(DeviceId::Unknown) | None => PortKind::Unknown,
        };

        Some(PortInfo {
            description: self.registry_string(device, SPDRP_FRIENDLYNAME),
            kind,
            ..PortInfo::new(name)
        })
    }

    /// The `PortName` value in the device's hardware key, such as `"COM3"`.
    fn port_name(&self, device: &SP_DEVINFO_DATA) -> Option<String> {
        // SAFETY: `self.0` is a live set and `device` came from it.
        let key = unsafe {
            SetupDiOpenDevRegKey(self.0, device, DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_READ)
        };
        if key.is_null() || ptr::eq(key, INVALID_HANDLE_VALUE) {
            return None;
        }
        let key = RegKey(key);

        let mut data = [0u16; MAX_LEN];
        let mut data_bytes = size_of_val(&data) as u32;
        let mut kind = 0;
        // SAFETY: `key` is open; the name is null-terminated; the lengths match the buffer.
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                w!("PortName"),
                ptr::null(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut data_bytes,
            )
        };
        (status == 0 && kind == REG_SZ)
            .then(|| from_wide(&data[..data_bytes as usize / 2]))
            .flatten()
    }

    fn instance_id(&self, device: &SP_DEVINFO_DATA) -> Option<String> {
        let mut buf = [0u16; MAX_LEN];
        // SAFETY: `self.0` is a live set, `device` came from it, the length matches `buf`.
        let ok = unsafe {
            SetupDiGetDeviceInstanceIdW(
                self.0,
                device,
                buf.as_mut_ptr(),
                buf.len() as u32,
                ptr::null_mut(),
            )
        };
        (ok != 0).then(|| from_wide(&buf)).flatten()
    }

    /// A string (or the first string of a multi-string) device registry property.
    fn registry_string(
        &self,
        device: &SP_DEVINFO_DATA,
        property: SETUP_DI_REGISTRY_PROPERTY,
    ) -> Option<String> {
        let mut buf = [0u16; MAX_LEN];
        // SAFETY: `self.0` is a live set, `device` came from it, the byte length matches `buf`.
        let ok = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                self.0,
                device,
                property,
                ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                size_of_val(&buf) as u32,
                ptr::null_mut(),
            )
        };
        (ok != 0).then(|| from_wide(&buf)).flatten()
    }

    /// The product string from the USB descriptor.
    fn bus_reported_description(&self, device: &SP_DEVINFO_DATA) -> Option<String> {
        let mut buf = [0u16; MAX_LEN];
        let mut kind = 0;
        // SAFETY: `self.0` is a live set, `device` came from it, the byte length matches `buf`.
        let ok = unsafe {
            SetupDiGetDevicePropertyW(
                self.0,
                device,
                &DEVPKEY_Device_BusReportedDeviceDesc,
                &mut kind,
                buf.as_mut_ptr().cast(),
                size_of_val(&buf) as u32,
                ptr::null_mut(),
                0,
            )
        };
        (ok != 0 && kind == DEVPROP_TYPE_STRING)
            .then(|| from_wide(&buf))
            .flatten()
    }
}

impl Drop for DeviceSet {
    fn drop(&mut self) {
        // SAFETY: the set came from `SetupDiGetClassDevsW` and is destroyed once.
        unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

fn parent_instance_id(device: u32) -> Option<String> {
    let mut parent = 0;
    // SAFETY: `device` is a device instance handle from SetupAPI; `parent` is a valid out pointer.
    if unsafe { CM_Get_Parent(&mut parent, device, 0) } != CR_SUCCESS {
        return None;
    }
    let mut buf = [0u16; MAX_LEN];
    // SAFETY: `parent` came from `CM_Get_Parent`; the length matches `buf`.
    let status = unsafe { CM_Get_Device_IDW(parent, buf.as_mut_ptr(), buf.len() as u32, 0) };
    (status == CR_SUCCESS).then(|| from_wide(&buf)).flatten()
}

/// Decodes UTF-16 up to the first NUL. Empty or invalid strings become `None`.
fn from_wide(units: &[u16]) -> Option<String> {
    let units = units.split(|&u| u == 0).next().unwrap_or_default();
    String::from_utf16(units).ok().filter(|s| !s.is_empty())
}

struct RegKey(HKEY);

impl RegKey {
    fn open(subkey: *const u16) -> io::Result<Self> {
        let mut key = ptr::null_mut();
        // SAFETY: `subkey` is a null-terminated wide string from `w!`.
        let status = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey, 0, KEY_READ, &mut key) };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        Ok(Self(key))
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        // SAFETY: the key is open and closed exactly once.
        unsafe { RegCloseKey(self.0) };
    }
}
