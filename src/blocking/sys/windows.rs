//! Blocking I/O on Windows: overlapped `ReadFile`/`WriteFile` that wait for
//! completion. Overlapped I/O is what lets `PurgeComm` abort a read that is
//! blocked on another thread.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use crate::sys::{self, RtsControl};
use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::CreateEventW;

/// The port handle, shared by a stream and its split halves.
#[derive(Debug, Clone)]
pub(crate) struct InnerStream {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    handle: OwnedHandle,
    /// Read and write timeouts live in one `COMMTIMEOUTS` per handle, so a
    /// change to one must rewrite both under a lock.
    timeouts: Mutex<Timeouts>,
}

#[derive(Debug, Clone, Copy)]
struct Timeouts {
    read: Option<Duration>,
    write: Option<Duration>,
}

impl InnerStream {
    pub(crate) fn open<P: AsRef<str>, D: Direction>(
        config: &SerialConfig<P, D>,
    ) -> io::Result<Self> {
        let timeouts = Timeouts {
            read: config.read_timeout(),
            write: config.write_timeout(),
        };
        sys::check_timeout(timeouts.read)?;
        sys::check_timeout(timeouts.write)?;

        let handle = sys::open(config, sys::comm_timeouts(timeouts.read, timeouts.write))?;
        Ok(Self {
            shared: Arc::new(Shared {
                handle,
                timeouts: Mutex::new(timeouts),
            }),
        })
    }

    pub(crate) fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let len = clamp_len(buf.len());
        loop {
            // SAFETY: `buf` stays borrowed until `overlapped_io` has waited for completion.
            let n = unsafe {
                self.overlapped_io(|handle, overlapped| {
                    ReadFile(handle, buf.as_mut_ptr(), len, ptr::null_mut(), overlapped)
                })
            }?;
            if n > 0 {
                return Ok(n);
            }
            // Zero bytes means the COMMTIMEOUTS read timeout expired. With no
            // timeout set, that's the 49.7-day cap, so wait again.
            if self.read_timeout().is_some() {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
    }

    pub(crate) fn write(&self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let len = clamp_len(buf.len());
        // SAFETY: `buf` stays borrowed until `overlapped_io` has waited for completion.
        let n = unsafe {
            self.overlapped_io(|handle, overlapped| {
                WriteFile(handle, buf.as_ptr(), len, ptr::null_mut(), overlapped)
            })
        }?;
        // A short write means the write timeout expired part-way.
        if n == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(n)
    }

    pub(crate) fn purge(&self, what: Purge) -> io::Result<()> {
        sys::purge(&self.shared.handle, what)
    }

    pub(crate) fn bytes_to_read(&self) -> io::Result<usize> {
        Ok(sys::queue_lengths(&self.shared.handle)?.0)
    }

    pub(crate) fn bytes_to_write(&self) -> io::Result<usize> {
        Ok(sys::queue_lengths(&self.shared.handle)?.1)
    }

    pub(crate) fn as_handle(&self) -> BorrowedHandle<'_> {
        self.shared.handle.as_handle()
    }

    pub(crate) fn flush_hardware(&self) -> io::Result<()> {
        sys::flush_hardware(&self.shared.handle)
    }

    pub(crate) fn set_rts(&self, level: bool) -> io::Result<()> {
        sys::set_rts(&self.shared.handle, level)
    }

    /// Switches to automatic RS-485 mode, where the driver toggles RTS.
    pub(crate) fn enable_auto_rts(&self) -> io::Result<()> {
        sys::set_rts_control(&self.shared.handle, RtsControl::Toggle)
    }

    /// Returns RTS to manual control, starting low.
    pub(crate) fn disable_auto_rts(&self) -> io::Result<()> {
        sys::set_rts_control(&self.shared.handle, RtsControl::Disable)
    }

    pub(crate) fn read_timeout(&self) -> Option<Duration> {
        self.timeouts().read
    }

    pub(crate) fn write_timeout(&self) -> Option<Duration> {
        self.timeouts().write
    }

    pub(crate) fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.update_timeouts(|t| t.read = timeout, timeout)
    }

    pub(crate) fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.update_timeouts(|t| t.write = timeout, timeout)
    }

    fn update_timeouts(
        &self,
        change: impl FnOnce(&mut Timeouts),
        timeout: Option<Duration>,
    ) -> io::Result<()> {
        sys::check_timeout(timeout)?;
        let mut current = self.timeouts();
        let mut next = *current;
        change(&mut next);
        sys::set_timeouts(
            &self.shared.handle,
            &sys::comm_timeouts(next.read, next.write),
        )?;
        *current = next;
        Ok(())
    }

    fn timeouts(&self) -> MutexGuard<'_, Timeouts> {
        // The guarded data is two `Copy` fields, so a poisoned lock is still consistent.
        self.shared
            .timeouts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts one overlapped operation and waits for it to finish.
    ///
    /// # Safety
    ///
    /// Any buffer `start` hands to the OS must stay valid until this returns.
    /// It does, because this waits for completion before returning.
    unsafe fn overlapped_io(
        &self,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
    ) -> io::Result<usize> {
        let handle = sys::raw(&self.shared.handle);
        let event = Event::new()?;
        // SAFETY: an all-zero OVERLAPPED is the documented starting state.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = sys::raw(&event.0);

        if start(handle, &mut overlapped) == 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                return Err(sys::map_io_error(err));
            }
        }

        let mut transferred = 0;
        // SAFETY: `overlapped` belongs to the operation started above; `bWait = TRUE`
        // means this only returns once the operation is complete.
        let done = unsafe { GetOverlappedResult(handle, &overlapped, &mut transferred, 1) };
        sys::check(done).map_err(sys::map_io_error)?;
        Ok(transferred as usize)
    }
}

/// A manual-reset event for one overlapped operation.
///
/// Creating one per call is cheap next to a serial transfer. Caching it per
/// half is possible later if profiling says so.
struct Event(OwnedHandle);

impl Event {
    fn new() -> io::Result<Self> {
        // SAFETY: null attributes and name are allowed; manual reset, initially unsignalled.
        let handle = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `handle` is a fresh event handle that nothing else owns.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }
}

impl AsRawHandle for Event {
    fn as_raw_handle(&self) -> HANDLE {
        self.0.as_raw_handle()
    }
}

/// `ReadFile`/`WriteFile` take a `u32` length; longer buffers get a partial transfer.
fn clamp_len(len: usize) -> u32 {
    len.try_into().unwrap_or(u32::MAX)
}
