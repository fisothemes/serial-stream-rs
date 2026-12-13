//! An open port: its handle, plus the state that every stream, half and
//! `LineControls` on it shares. Everything except reading and writing data
//! happens here.

use super::{
    Event, RtsControl, check, comm_timeouts, dcb, get_comm_state, map_io_error, set_comm_state,
};
use crate::sys::{LineSettings, Setting};
use crate::{LineChange, ModemStatus, Purge};
use std::io;
use std::os::windows::io::{AsRawHandle, BorrowedHandle};
use std::ptr;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::Communication::{
    CE_BREAK, CLRDTR, CLRRTS, COMSTAT, ClearCommBreak, ClearCommError, DCB, EV_BREAK, EV_CTS,
    EV_DSR, EV_RING, EV_RLSD, EscapeCommFunction, GetCommModemStatus, MS_CTS_ON, MS_DSR_ON,
    MS_RING_ON, MS_RLSD_ON, PURGE_RXABORT, PURGE_RXCLEAR, PURGE_TXABORT, PURGE_TXCLEAR, PurgeComm,
    SETDTR, SETRTS, SetCommBreak, SetCommMask, SetCommTimeouts, WaitCommEvent,
};
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::FlushFileBuffers;
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{
    INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};

/// The events [`Port::wait_line_change`] wakes on.
const LINE_EVENTS: u32 = EV_CTS | EV_DSR | EV_RLSD | EV_RING | EV_BREAK;

/// DTR and RTS as they were last set.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OutputLines {
    pub(crate) dtr: bool,
    pub(crate) rts: bool,
}

/// An open port. `H` owns the handle: an `OwnedHandle` for the blocking
/// stream, tokio's pipe for the async one.
#[derive(Debug)]
pub(crate) struct Port<H> {
    io: H,
    /// Windows doesn't record DTR and RTS levels set with
    /// `EscapeCommFunction` in the port's stored settings, so rewriting the
    /// settings would bring back old levels (serial2 #70). Every rewrite puts
    /// these back instead, as pyserial does. The lock also keeps a level change
    /// and a settings change on two threads from undoing each other.
    lines: Mutex<OutputLines>,
    /// Windows allows one pending line-change wait per port, so a second wait
    /// queues here instead of failing.
    line_wait: Mutex<()>,
}

/// Ends a [`Port::wait_line_change`] from another thread at once.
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

impl<H: AsRawHandle> Port<H> {
    pub(crate) fn new(io: H, lines: OutputLines) -> Self {
        let port = Self {
            io,
            lines: Mutex::new(lines),
            line_wait: Mutex::new(()),
        };
        // Start recording line events now, so changes between two waits are
        // queued for the next one instead of missed. Best effort: a driver
        // that can't report line events still opens, and only
        // `wait_line_change` fails on it.
        // SAFETY: the handle is a live comm handle.
        let _ = unsafe { SetCommMask(port.raw(), LINE_EVENTS) };
        port
    }

    /// Hands the handle to a different owner, keeping the shared state.
    // Only the tokio stream wraps the handle.
    #[cfg_attr(not(feature = "tokio"), allow(dead_code))]
    pub(crate) fn map_io<G>(self, change: impl FnOnce(H) -> io::Result<G>) -> io::Result<Port<G>> {
        Ok(Port {
            io: change(self.io)?,
            lines: self.lines,
            line_wait: self.line_wait,
        })
    }

    /// Whatever owns the handle.
    // Only the tokio stream wraps the handle.
    #[cfg_attr(not(feature = "tokio"), allow(dead_code))]
    pub(crate) fn io(&self) -> &H {
        &self.io
    }

    pub(crate) fn raw(&self) -> HANDLE {
        self.io.as_raw_handle()
    }

    pub(crate) fn handle(&self) -> BorrowedHandle<'_> {
        // SAFETY: the handle stays open for as long as `self.io`, which this borrow keeps alive.
        unsafe { BorrowedHandle::borrow_raw(self.raw()) }
    }

    pub(crate) fn set_timeouts(
        &self,
        read: Option<Duration>,
        write: Option<Duration>,
    ) -> io::Result<()> {
        // SAFETY: the handle is a live comm handle and the struct is valid.
        check(unsafe { SetCommTimeouts(self.raw(), &comm_timeouts(read, write)) })
    }

    pub(crate) fn purge(&self, what: Purge) -> io::Result<()> {
        let read = PURGE_RXABORT | PURGE_RXCLEAR;
        let write = PURGE_TXABORT | PURGE_TXCLEAR;
        let flags = match what {
            Purge::Read => read,
            Purge::Write => write,
            Purge::Both => read | write,
        };
        // SAFETY: the handle is a live comm handle.
        check(unsafe { PurgeComm(self.raw(), flags) })
    }

    /// Bytes waiting in the driver's receive and transmit queues.
    pub(crate) fn queue_lengths(&self) -> io::Result<(usize, usize)> {
        let mut errors = 0;
        // SAFETY: an all-zero COMSTAT is valid; `ClearCommError` fills it in.
        let mut status: COMSTAT = unsafe { std::mem::zeroed() };
        // This also clears the driver's line-error flags. The port is opened
        // with `fAbortOnError` off, so nothing depends on them.
        // SAFETY: the handle is a live comm handle and both out pointers are valid.
        check(unsafe { ClearCommError(self.raw(), &mut errors, &mut status) })?;
        Ok((status.cbInQue as usize, status.cbOutQue as usize))
    }

    /// Blocks until the driver reports its transmit buffer empty.
    ///
    /// USB adapters may report empty before the last bit has left the wire.
    pub(crate) fn flush_hardware(&self) -> io::Result<()> {
        // SAFETY: the handle is a live comm handle.
        check(unsafe { FlushFileBuffers(self.raw()) })
    }

    pub(crate) fn line_settings(&self) -> io::Result<LineSettings> {
        dcb::read(&get_comm_state(&self.io)?)
    }

    pub(crate) fn set_line_setting(&self, setting: Setting) -> io::Result<()> {
        self.update_settings(|state| dcb::set(state, setting))
    }

    pub(crate) fn set_dtr(&self, level: bool) -> io::Result<()> {
        let mut lines = self.lines();
        self.escape(if level { SETDTR } else { CLRDTR })?;
        lines.dtr = level;
        Ok(())
    }

    /// Drives RTS by hand, if nothing else owns it.
    pub(crate) fn set_rts(&self, level: bool) -> io::Result<()> {
        let mut lines = self.lines();
        match dcb::rts_control(&get_comm_state(&self.io)?) {
            RtsControl::Enable | RtsControl::Disable => {
                self.escape(if level { SETRTS } else { CLRRTS })?;
                lines.rts = level;
                Ok(())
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
    pub(crate) fn enable_auto_rts(&self) -> io::Result<()> {
        self.update_settings(|state| dcb::set_rts_control(state, RtsControl::Toggle))
    }

    /// Takes RTS back from the driver, starting low.
    pub(crate) fn disable_auto_rts(&self) -> io::Result<()> {
        self.lines().rts = false;
        self.update_settings(|state| dcb::set_rts_control(state, RtsControl::Disable))
    }

    pub(crate) fn set_break(&self, on: bool) -> io::Result<()> {
        // SAFETY: the handle is a live comm handle.
        check(unsafe {
            if on {
                SetCommBreak(self.raw())
            } else {
                ClearCommBreak(self.raw())
            }
        })
    }

    pub(crate) fn modem_status(&self) -> io::Result<ModemStatus> {
        let mut status = 0;
        // SAFETY: the handle is a live comm handle and `status` is a valid out pointer.
        check(unsafe { GetCommModemStatus(self.raw(), &mut status) })?;
        Ok(ModemStatus {
            cts: status & MS_CTS_ON != 0,
            dsr: status & MS_DSR_ON != 0,
            ri: status & MS_RING_ON != 0,
            cd: status & MS_RLSD_ON != 0,
        })
    }

    /// Waits until a modem line may have changed or a break arrived, then
    /// reads the actual state.
    ///
    /// Windows events can be spurious or late (com0com fires a CTS event at
    /// the start of a break, before the break event itself), so the event only
    /// says "look now". The returned state is what counts.
    ///
    /// `timeout` ends the wait with `TimedOut`, and `cancel` ends it with
    /// `Interrupted`.
    pub(crate) fn wait_line_change(
        &self,
        timeout: Option<Duration>,
        cancel: Option<&Cancel>,
    ) -> io::Result<LineChange> {
        let _one_at_a_time = self
            .line_wait
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let handle = self.raw();
        let event = Event::new()?;
        // SAFETY: an all-zero OVERLAPPED is the documented starting state.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        // The low bit stops Windows posting this completion to an I/O
        // completion port. The tokio stream's handle belongs to tokio's port,
        // which must never receive an OVERLAPPED it didn't create.
        overlapped.hEvent = (event.raw() as usize | 1) as HANDLE;
        let mut fired = 0;

        // SAFETY: `handle` is live; `fired` and `overlapped` outlive the
        // operation, because every path below waits for it to finish first.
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
        // `bytes_to_read` and `bytes_to_write` also clear CE_BREAK, so the flag
        // can be gone by now. The queued EV_BREAK event is what this relies
        // on; the flag only covers drivers that set it without the event.
        // SAFETY: `handle` is live; a null COMSTAT pointer is allowed.
        check(unsafe { ClearCommError(handle, &mut errors, ptr::null_mut()) })?;
        Ok(LineChange {
            modem_status: self.modem_status()?,
            break_received: fired & EV_BREAK != 0 || errors & CE_BREAK != 0,
        })
    }

    /// Reads the stored settings, lets `change` edit them, puts DTR and RTS
    /// back to their last-set levels, and writes them.
    fn update_settings(&self, change: impl FnOnce(&mut DCB)) -> io::Result<()> {
        let lines = self.lines();
        let mut state = get_comm_state(&self.io)?;
        change(&mut state);
        dcb::restore_lines(&mut state, *lines);
        set_comm_state(&self.io, &state)
    }

    fn lines(&self) -> MutexGuard<'_, OutputLines> {
        // Two plain booleans: a poisoned lock is still consistent.
        self.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn escape(&self, function: u32) -> io::Result<()> {
        // SAFETY: the handle is a live comm handle.
        check(unsafe { EscapeCommFunction(self.raw(), function) })
    }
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

/// Whole milliseconds, rounded up, capped below `INFINITE`.
fn millis(duration: Duration) -> u32 {
    let ms = duration.as_nanos().div_ceil(1_000_000);
    ms.min(u128::from(INFINITE - 1)) as u32
}
