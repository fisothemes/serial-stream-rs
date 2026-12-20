//! Unix error helpers, shared by the Linux backend and the stand-in for other
//! systems.

use std::io;

/// Turns a `-1` return into the OS error, mapped like every other I/O error.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))] // only the backends make calls
pub(crate) fn check(ret: libc::c_int) -> io::Result<libc::c_int> {
    if ret == -1 {
        Err(map_io_error(io::Error::last_os_error()))
    } else {
        Ok(ret)
    }
}

/// An unplugged USB adapter fails every call with one of these, depending on
/// the driver and how far the kernel got in removing it. Report them all as
/// `NotConnected`, as on Windows.
pub(crate) fn map_io_error(err: io::Error) -> io::Error {
    match err.raw_os_error() {
        Some(libc::EIO | libc::ENXIO | libc::ENODEV) => not_connected(),
        _ => err,
    }
}

pub(crate) fn not_connected() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "the serial device is gone")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_gone_becomes_not_connected() {
        for errno in [libc::EIO, libc::ENXIO, libc::ENODEV] {
            let err = map_io_error(io::Error::from_raw_os_error(errno));
            assert_eq!(err.kind(), io::ErrorKind::NotConnected);
        }
    }

    #[test]
    fn other_errors_pass_through() {
        let err = map_io_error(io::Error::from_raw_os_error(libc::EACCES));
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }
}
