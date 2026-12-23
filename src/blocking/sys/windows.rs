//! Blocking I/O on Windows: overlapped `ReadFile`/`WriteFile` that wait for
//! completion. Overlapped I/O is what lets `PurgeComm` abort a read that is
//! blocked on another thread.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use crate::sys::{self, Event, Port};
use std::io;
use std::os::windows::io::{BorrowedHandle, OwnedHandle};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

/// The port, shared by a stream, its split halves and their `LineControls`.
#[derive(Debug, Clone)]
pub(crate) struct InnerStream {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    port: Port<OwnedHandle>,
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
        // Like `TcpStream`, a new stream has no timeouts.
        let timeouts = Timeouts {
            read: None,
            write: None,
        };
        let port = sys::open(config, timeouts.read, timeouts.write)
            .map_err(|err| sys::with_port(config.port().as_str(), err))?;
        Ok(Self {
            shared: Arc::new(Shared {
                port,
                timeouts: Mutex::new(timeouts),
            }),
        })
    }

    pub(crate) fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let len = clamp_len(buf.len());
        // Read once, as on Unix: a timeout change applies from the next read.
        let timed = self.read_timeout().is_some();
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
            if timed {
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
        self.port().purge(what)
    }

    pub(crate) fn bytes_to_read(&self) -> io::Result<usize> {
        Ok(self.port().queue_lengths()?.0)
    }

    pub(crate) fn bytes_to_write(&self) -> io::Result<usize> {
        Ok(self.port().queue_lengths()?.1)
    }

    pub(crate) fn port(&self) -> &Port<OwnedHandle> {
        &self.shared.port
    }

    pub(crate) fn handle(&self) -> BorrowedHandle<'_> {
        self.port().handle()
    }

    /// Whether this is the only copy, so no stream, half or `LineControls`
    /// shares the port.
    pub(crate) fn is_unique(&self) -> bool {
        Arc::strong_count(&self.shared) == 1
    }

    pub(crate) fn flush_hardware(&self) -> io::Result<()> {
        self.port().flush_hardware()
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
        self.port().set_timeouts(next.read, next.write)?;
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
        let handle = self.port().raw();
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
