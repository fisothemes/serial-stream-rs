//! Win32 serial port primitives.
//!
//! Everything here works on a handle opened with `FILE_FLAG_OVERLAPPED`. The
//! blocking stream does its own overlapped reads and writes on that handle;
//! the tokio stream hands it to tokio's IOCP driver.

mod dcb;
mod port;
mod ports;

use dcb::RtsControl;
#[cfg(feature = "tokio")]
pub(crate) use port::Cancel;
pub(crate) use port::{OutputLines, Port};
pub(crate) use ports::available_ports;

use crate::config::{Direction, DirectionKind};
use crate::{FlowControl, Purge, SerialConfig};
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::time::Duration;
use windows_sys::Win32::Devices::Communication::{COMMTIMEOUTS, DCB, GetCommState, SetCommState};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_DEVICE_NOT_CONNECTED, ERROR_DEVICE_REMOVED, ERROR_OPERATION_ABORTED,
    GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, OPEN_EXISTING};
use windows_sys::Win32::System::Threading::CreateEventW;

/// Longest port name accepted, in UTF-16 units, including the `\\.\` prefix.
const MAX_PATH_LEN: usize = 256;

/// With `ReadIntervalTimeout` and `ReadTotalTimeoutMultiplier` at `MAXDWORD`, a
/// read returns as soon as any byte arrives, or after the constant expires.
/// The constant must stay below `MAXDWORD`, so "no timeout" is about 49.7 days.
const READ_WAIT_FOREVER: u32 = u32::MAX - 1;

/// Opens and configures the port. The handle is overlapped.
pub(crate) fn open<P: AsRef<str>, D: Direction>(
    config: &SerialConfig<P, D>,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
) -> io::Result<Port<OwnedHandle>> {
    crate::sys::check_config(config)?;
    let rts = initial_rts_control(config)?;
    let handle = create_file(config.port().as_str())?;

    let mut dcb = get_comm_state(&handle)?;
    dcb::apply(&mut dcb, config, rts);
    set_comm_state(&handle, &dcb)?;
    crate::sys::check_applied_config(config, &dcb::read(&get_comm_state(&handle)?)?)?;

    let lines = OutputLines {
        dtr: config.dtr(),
        rts: config.rts(),
    };
    let port = Port::new(handle, lines);
    port.set_timeouts(read_timeout, write_timeout)?;
    // Drop anything the driver buffered before we opened the port, as pyserial does.
    port.purge(Purge::Both)?;
    Ok(port)
}

/// Converts the crate's timeouts to `COMMTIMEOUTS`.
///
/// A `None` read timeout still produces a (49.7 day) timeout; callers that want
/// to wait forever retry on a zero-byte read.
fn comm_timeouts(read: Option<Duration>, write: Option<Duration>) -> COMMTIMEOUTS {
    COMMTIMEOUTS {
        ReadIntervalTimeout: u32::MAX,
        ReadTotalTimeoutMultiplier: u32::MAX,
        ReadTotalTimeoutConstant: read.map_or(READ_WAIT_FOREVER, millis),
        WriteTotalTimeoutMultiplier: 0,
        // Zero means no write timeout.
        WriteTotalTimeoutConstant: write.map_or(0, millis),
    }
}

/// Gives the errors an open port can fail with a clearer kind and message.
///
/// - A purge aborts pending reads and writes with "The I/O operation has been
///   aborted". That becomes `ConnectionAborted`. `Interrupted` would be wrong:
///   `read_exact`, `write_all` and `BufRead` retry on it, so a purge would never
///   wake them.
/// - An unplugged adapter fails every call on its open handle, usually with
///   "Access is denied" (checked with a CH340). On an open handle that can only
///   mean the device is gone, so it becomes `NotConnected`, along with the
///   explicit "device not connected" and "device removed" codes. Opening a
///   port another program holds also says "Access is denied", but that comes
///   from `CreateFileW`, before this mapping applies.
pub(crate) fn map_io_error(err: io::Error) -> io::Error {
    const DEVICE_GONE: [u32; 3] = [
        ERROR_ACCESS_DENIED,
        ERROR_DEVICE_NOT_CONNECTED,
        ERROR_DEVICE_REMOVED,
    ];

    if is_aborted(&err) {
        return io::Error::new(
            io::ErrorKind::ConnectionAborted,
            "serial I/O aborted by purge",
        );
    }
    match err.raw_os_error() {
        Some(code) if DEVICE_GONE.contains(&(code as u32)) => io::Error::new(
            io::ErrorKind::NotConnected,
            format!("serial device disconnected (os error {code})"),
        ),
        _ => err,
    }
}

pub(crate) fn is_aborted(err: &io::Error) -> bool {
    err.raw_os_error() == Some(ERROR_OPERATION_ABORTED as i32)
}

/// A manual-reset event for one overlapped operation.
///
/// Creating one per call is cheap next to a serial transfer.
pub(crate) struct Event(OwnedHandle);

impl Event {
    pub(crate) fn new() -> io::Result<Self> {
        // SAFETY: null attributes and name are allowed; manual reset, initially unsignalled.
        let handle = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `handle` is a fresh event handle that nothing else owns.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    pub(crate) fn raw(&self) -> HANDLE {
        self.0.as_raw_handle()
    }
}

pub(crate) fn raw(handle: &impl AsRawHandle) -> HANDLE {
    handle.as_raw_handle()
}

/// Turns a failed Win32 call on an open port into an error, mapped by [`map_io_error`].
pub(crate) fn check(ret: i32) -> io::Result<()> {
    if ret == 0 {
        Err(map_io_error(io::Error::last_os_error()))
    } else {
        Ok(())
    }
}

/// Picks the RTS mode for the direction, rejecting combinations Windows can't do.
fn initial_rts_control<P: AsRef<str>, D: Direction>(
    config: &SerialConfig<P, D>,
) -> io::Result<RtsControl> {
    let hardware_flow = config.flow_control() == FlowControl::Hardware;

    match config.mode().kind() {
        DirectionKind::Full if hardware_flow => Ok(RtsControl::Handshake),
        DirectionKind::Full => Ok(RtsControl::from_level(config.rts())),

        _ if hardware_flow => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "hardware flow control uses RTS, so it can't be combined with half-duplex mode",
        )),
        DirectionKind::Half => Ok(RtsControl::from_level(config.rts())),
        DirectionKind::AutoHalf(auto) => {
            let defaults = crate::AutoHalfDuplex::default();
            let unsupported = auto.delay_before_send() != defaults.delay_before_send()
                || auto.delay_after_send() != defaults.delay_after_send()
                || auto.invert_rts() != defaults.invert_rts()
                || auto.terminate_bus() != defaults.terminate_bus();
            if unsupported {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Windows RS-485 mode only toggles RTS; RTS delays, inverted RTS \
                     and bus termination are not available",
                ));
            }
            Ok(RtsControl::Toggle)
        }
    }
}

/// Opens `\\.\<name>` (the device namespace, needed for COM10 and up) without allocating.
fn create_file(name: &str) -> io::Result<OwnedHandle> {
    const PREFIX: &str = r"\\.\";
    let prefix = if name.starts_with(r"\\") { "" } else { PREFIX };

    let mut path = [0u16; MAX_PATH_LEN];
    for (i, unit) in prefix.encode_utf16().chain(name.encode_utf16()).enumerate() {
        // Leave room for the terminating NUL.
        if unit == 0 || i + 1 >= path.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid serial port name",
            ));
        }
        path[i] = unit;
    }

    // SAFETY: `path` is null-terminated; the other arguments are plain values or null.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0, // serial ports can't be shared
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `handle` is a fresh, valid handle that nothing else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn get_comm_state(handle: &impl AsRawHandle) -> io::Result<DCB> {
    // SAFETY: an all-zero DCB is valid; `GetCommState` fills it in.
    let mut dcb: DCB = unsafe { std::mem::zeroed() };
    dcb.DCBlength = size_of::<DCB>() as u32;
    // SAFETY: `handle` is a live comm handle and `dcb` is a valid out pointer.
    check(unsafe { GetCommState(raw(handle), &mut dcb) })?;
    Ok(dcb)
}

fn set_comm_state(handle: &impl AsRawHandle, dcb: &DCB) -> io::Result<()> {
    // SAFETY: `handle` is a live comm handle and `dcb` came from `GetCommState`.
    check(unsafe { SetCommState(raw(handle), dcb) })
}

/// Rounds up so a sub-millisecond timeout doesn't become "no timeout", and
/// stays below `MAXDWORD`, which has special meanings in `COMMTIMEOUTS`.
fn millis(duration: Duration) -> u32 {
    let ms = duration.as_nanos().div_ceil(1_000_000);
    ms.clamp(1, READ_WAIT_FOREVER as u128) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(code: u32) -> io::ErrorKind {
        map_io_error(io::Error::from_raw_os_error(code as i32)).kind()
    }

    #[test]
    fn device_gone_becomes_not_connected() {
        for code in [
            ERROR_ACCESS_DENIED,
            ERROR_DEVICE_NOT_CONNECTED,
            ERROR_DEVICE_REMOVED,
        ] {
            assert_eq!(
                kind_of(code),
                io::ErrorKind::NotConnected,
                "os error {code}"
            );
        }
    }

    #[test]
    fn purge_becomes_connection_aborted() {
        assert_eq!(
            kind_of(ERROR_OPERATION_ABORTED),
            io::ErrorKind::ConnectionAborted
        );
    }

    #[test]
    fn other_errors_pass_through() {
        let err = map_io_error(io::Error::from_raw_os_error(31));
        assert_eq!(err.raw_os_error(), Some(31));
    }
}
