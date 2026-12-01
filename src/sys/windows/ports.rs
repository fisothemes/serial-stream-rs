//! Port discovery through the `SERIALCOMM` registry key.

use std::io;
use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
};
use windows_sys::w;

/// Longest value name or port name we expect. Entries that don't fit are skipped.
const MAX_LEN: usize = 256;

/// Lists the COM port names (`"COM3"`, ...) Windows currently knows about.
pub(crate) fn available_ports() -> io::Result<Vec<String>> {
    let key = match RegKey::open(w!("HARDWARE\\DEVICEMAP\\SERIALCOMM")) {
        Ok(key) => key,
        // The key only exists once a serial port has been present.
        Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };

    let mut ports = Vec::new();
    let mut name = [0u16; MAX_LEN];
    let mut data = [0u16; MAX_LEN];

    for index in 0.. {
        let mut name_len = name.len() as u32;
        let mut data_bytes = size_of_val(&data) as u32;
        let mut kind = 0;

        // SAFETY: every pointer refers to a live local, and the lengths match their buffers.
        let status = unsafe {
            RegEnumValueW(
                key.0,
                index,
                name.as_mut_ptr(),
                &mut name_len,
                ptr::null(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut data_bytes,
            )
        };

        match status {
            0 if kind == REG_SZ => {
                let units = &data[..data_bytes as usize / 2];
                let units = units.split(|&u| u == 0).next().unwrap_or_default();
                if let Ok(port) = String::from_utf16(units) {
                    ports.push(port);
                }
            }
            0 | ERROR_MORE_DATA => continue,
            ERROR_NO_MORE_ITEMS => break,
            err => return Err(io::Error::from_raw_os_error(err as i32)),
        }
    }

    ports.sort_by_key(|port| com_number(port));
    Ok(ports)
}

/// Sorts `COM2` before `COM10`. Non-`COM` names go last.
fn com_number(port: &str) -> (u32, String) {
    let number = port.strip_prefix("COM").and_then(|n| n.parse().ok());
    (number.unwrap_or(u32::MAX), port.to_owned())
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
        // SAFETY: the key was opened by `RegKey::open` and is closed exactly once.
        unsafe { RegCloseKey(self.0) };
    }
}
