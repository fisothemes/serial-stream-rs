//! Line control on an open port: settings, modem lines, breaks and
//! line-change events.

use super::{Event, RtsControl, check, dcb, get_comm_state, map_io_error, raw, set_comm_state};
use crate::sys::{LineSettings, Setting};
use crate::{LineChange, ModemStatus};
use std::io;
use std::os::windows::io::AsRawHandle;
use std::ptr;
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::Communication::{
    CE_BREAK, CLRDTR, CLRRTS, ClearCommBreak, ClearCommError, EV_BREAK, EV_CTS, EV_DSR, EV_RING,
    EV_RLSD, EscapeCommFunction, GetCommModemStatus, MS_CTS_ON, MS_DSR_ON, MS_RING_ON, MS_RLSD_ON,
    SETDTR, SETRTS, SetCommBreak, SetCommMask, WaitCommEvent,
};
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{
    INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};

/// The events [`wait_line_change`] wakes on.
pub(crate) const LINE_EVENTS: u32 = EV_CTS | EV_DSR | EV_RLSD | EV_RING | EV_BREAK;

/// Ends a [`wait_line_change`] from another thread at once.
///
/// The tokio stream signals it when a wait's future is dropped.
pub(crate) struct Cancel(Event);

// Only the tokio stream cancels waits.
#[cfg_attr(not(feature = "tokio"), allow(dead_code))]
impl Cancel {
    pub(crate) fn new() -> io::Result<Self> {
        Event::new().map(Self)
    }

    pub(crate) fn signal(&self) {
        // SAFETY: the event handle is live for as long as `self`.
        unsafe { SetEvent(self.0.raw()) };
    }
}

/// Starts recording line events. Called once at open, so changes that happen
/// between two waits are queued for the next one instead of being missed.
pub(crate) fn watch_line_events(port: &impl AsRawHandle) -> io::Result<()> {
    // SAFETY: `port` is a live comm handle.
    check(unsafe { SetCommMask(raw(port), LINE_EVENTS) })
}

pub(crate) fn line_settings(port: &impl AsRawHandle) -> io::Result<LineSettings> {
    dcb::read(&get_comm_state(port)?)
}

pub(crate) fn set_line_setting(port: &impl AsRawHandle, setting: Setting) -> io::Result<()> {
    let mut state = get_comm_state(port)?;
    dcb::set(&mut state, setting);
    set_comm_state(port, &state)
}

pub(crate) fn set_dtr(port: &impl AsRawHandle, level: bool) -> io::Result<()> {
    escape(port, if level { SETDTR } else { CLRDTR })
}

/// Drives RTS by hand, if nothing else owns it.
pub(crate) fn set_rts(port: &impl AsRawHandle, level: bool) -> io::Result<()> {
    match dcb::rts_control(&get_comm_state(port)?) {
        RtsControl::Enable | RtsControl::Disable => {
            escape(port, if level { SETRTS } else { CLRRTS })
        }
        RtsControl::Handshake => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "RTS is driven by hardware flow control; turn flow control off to set it",
        )),
        RtsControl::Toggle => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "RTS is driven by the driver in RS-485 mode",
        )),
    }
}

/// Hands RTS to the driver's RS-485 toggle.
pub(crate) fn enable_auto_rts(port: &impl AsRawHandle) -> io::Result<()> {
    set_rts_control(port, RtsControl::Toggle)
}

/// Takes RTS back from the driver, starting low.
pub(crate) fn disable_auto_rts(port: &impl AsRawHandle) -> io::Result<()> {
    set_rts_control(port, RtsControl::Disable)
}

pub(crate) fn set_break(port: &impl AsRawHandle, on: bool) -> io::Result<()> {
    // SAFETY: `port` is a live comm handle.
    check(unsafe {
        if on {
            SetCommBreak(raw(port))
        } else {
            ClearCommBreak(raw(port))
        }
    })
}

pub(crate) fn modem_status(port: &impl AsRawHandle) -> io::Result<ModemStatus> {
    let mut status = 0;
    // SAFETY: `port` is a live comm handle and `status` is a valid out pointer.
    check(unsafe { GetCommModemStatus(raw(port), &mut status) })?;
    Ok(ModemStatus {
        cts: status & MS_CTS_ON != 0,
        dsr: status & MS_DSR_ON != 0,
        ri: status & MS_RING_ON != 0,
        cd: status & MS_RLSD_ON != 0,
    })
}

/// Waits until a modem line may have changed or a break arrived, then reads
/// the actual state.
///
/// Windows events can be spurious or late (com0com fires a CTS event at the
/// start of a break, before the break event itself), so the event only says
/// "look now". The returned state is what counts.
///
/// `timeout` ends the wait with `TimedOut`, and `cancel` ends it with
/// `Interrupted`. Callers hold the port's line-wait lock, because Windows
/// allows only one pending wait per port.
pub(crate) fn wait_line_change(
    port: &impl AsRawHandle,
    timeout: Option<Duration>,
    cancel: Option<&Cancel>,
) -> io::Result<LineChange> {
    let handle = raw(port);
    let event = Event::new()?;
    // SAFETY: an all-zero OVERLAPPED is the documented starting state.
    let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
    // The low bit stops Windows posting this completion to an I/O completion
    // port. The tokio stream's handle belongs to tokio's port, which must never
    // receive an OVERLAPPED it didn't create.
    overlapped.hEvent = (event.raw() as usize | 1) as HANDLE;
    let mut fired = 0;

    // SAFETY: `handle` is live; `fired` and `overlapped` outlive the operation,
    // because every path below waits for it to finish before returning.
    let started = unsafe { WaitCommEvent(handle, &mut fired, &mut overlapped) };
    if started == 0 {
        let err = io::Error::last_os_error();
        if err.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
            return Err(map_io_error(err));
        }
        wait_for_event(handle, &event, &overlapped, timeout, cancel)?;
        let mut transferred = 0;
        // SAFETY: the operation has completed, so reading its result is valid.
        check(unsafe { GetOverlappedResult(handle, &overlapped, &mut transferred, 0) })?;
    }

    let mut errors = 0;
    // SAFETY: `handle` is live; a null COMSTAT pointer is allowed.
    check(unsafe { ClearCommError(handle, &mut errors, ptr::null_mut()) })?;
    Ok(LineChange {
        modem_status: modem_status(port)?,
        break_received: fired & EV_BREAK != 0 || errors & CE_BREAK != 0,
    })
}

/// Waits for a pending `WaitCommEvent` to complete, or cancels it.
///
/// Either way the operation has finished when this returns, so the caller's
/// OVERLAPPED is no longer in use.
fn wait_for_event(
    handle: HANDLE,
    event: &Event,
    overlapped: &OVERLAPPED,
    timeout: Option<Duration>,
    cancel: Option<&Cancel>,
) -> io::Result<()> {
    let deadline = timeout.map(|timeout| Instant::now() + timeout);
    let mut events = vec![event.raw()];
    if let Some(cancel) = cancel {
        events.push(cancel.0.raw());
    }

    loop {
        let slice = deadline.map_or(INFINITE, |deadline| {
            millis(deadline.saturating_duration_since(Instant::now()))
        });
        // SAFETY: both handles are live events.
        let woke =
            unsafe { WaitForMultipleObjects(events.len() as u32, events.as_ptr(), 0, slice) };
        let error = match woke {
            WAIT_OBJECT_0 => return Ok(()),
            w if w == WAIT_OBJECT_0 + 1 => io::ErrorKind::Interrupted.into(),
            WAIT_TIMEOUT if deadline.is_some_and(|deadline| Instant::now() < deadline) => continue,
            WAIT_TIMEOUT => io::ErrorKind::TimedOut.into(),
            _ => io::Error::last_os_error(),
        };

        // Stop the operation and wait until Windows has let go of `overlapped`.
        // SAFETY: `overlapped` belongs to the pending operation on `handle`.
        unsafe {
            CancelIoEx(handle, overlapped);
            WaitForSingleObject(event.raw(), INFINITE);
        }
        return Err(error);
    }
}

fn escape(port: &impl AsRawHandle, function: u32) -> io::Result<()> {
    // SAFETY: `port` is a live comm handle.
    check(unsafe { EscapeCommFunction(raw(port), function) })
}

fn set_rts_control(port: &impl AsRawHandle, rts: RtsControl) -> io::Result<()> {
    let mut state = get_comm_state(port)?;
    dcb::set_rts_control(&mut state, rts);
    set_comm_state(port, &state)
}

/// Whole milliseconds, rounded up, capped below `INFINITE`.
fn millis(duration: Duration) -> u32 {
    let ms = duration.as_nanos().div_ceil(1_000_000);
    ms.min(u128::from(INFINITE - 1)) as u32
}
