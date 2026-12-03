//! Blocking I/O on Windows: overlapped `ReadFile`/`WriteFile` that wait for
//! completion. Overlapped I/O is what lets `PurgeComm` abort a read that is
//! blocked on another thread.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use crate::sys::{self, Event};
use std::io;
use std::os::windows::io::{AsHandle, BorrowedHandle, OwnedHandle};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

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
    /// Held for the length of a line-change wait. Windows allows one pending
    /// wait per port, so a second wait queues here instead of failing.
    line_wait: Mutex<()>,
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
        // Like `TcpStream`, a new stream has no timeouts.
        let timeouts = Timeouts {
            read: None,
            write: None,
        };
        let handle = sys::open(config, sys::comm_timeouts(timeouts.read, timeouts.write))?;
        Ok(Self {
            shared: Arc::new(Shared {
                handle,
                timeouts: Mutex::new(timeouts),
                line_wait: Mutex::new(()),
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

    pub(crate) fn port(&self) -> BorrowedHandle<'_> {
        self.shared.handle.as_handle()
    }

    /// Whether this is the only copy, so no stream, half or `LineControls`
    /// shares the port.
    pub(crate) fn is_unique(&self) -> bool {
        Arc::strong_count(&self.shared) == 1
    }

    pub(crate) fn lock_line_wait(&self) -> MutexGuard<'_, ()> {
        self.shared
            .line_wait
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn flush_hardware(&self) -> io::Result<()> {
        sys::flush_hardware(&self.shared.handle)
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
        overlapped.hEvent = event.raw();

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
        sys::check(done)?;
        Ok(transferred as usize)
    }
}

/// `ReadFile`/`WriteFile` take a `u32` length; longer buffers get a partial transfer.
fn clamp_len(len: usize) -> u32 {
    len.try_into().unwrap_or(u32::MAX)
}
