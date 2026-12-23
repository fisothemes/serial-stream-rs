//! Blocking I/O on Unix: a non-blocking descriptor plus `poll` (`select` on
//! macOS).
//!
//! Each wait also polls a wake pipe, one per direction. `purge` writes to it,
//! which is what lets a purge on one thread end a read or write blocked on
//! another, as on Windows.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use crate::sys::{self, Device, Port};
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The port, shared by a stream, its split halves and their `LineControls`.
#[derive(Debug, Clone)]
pub(crate) struct InnerStream {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    port: Port<Device>,
    timeouts: Mutex<Timeouts>,
    read_wake: Wake,
    write_wake: Wake,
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
        Ok(Self {
            shared: Arc::new(Shared {
                port: sys::open(config)
                    .map_err(|err| sys::with_port(config.port().as_str(), err))?,
                // Like `TcpStream`, a new stream has no timeouts.
                timeouts: Mutex::new(Timeouts {
                    read: None,
                    write: None,
                }),
                read_wake: Wake::new()?,
                write_wake: Wake::new()?,
            }),
        })
    }

    pub(crate) fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let deadline = self.read_timeout().map(|timeout| Instant::now() + timeout);
        let wake = &self.shared.read_wake;
        let started = wake.generation();
        loop {
            self.wait(libc::POLLIN, wake, started, deadline)?;
            // SAFETY: the descriptor is open and `buf` is valid for `buf.len()` bytes.
            let n = unsafe { libc::read(self.fd(), buf.as_mut_ptr().cast(), buf.len()) };
            match finish(n)? {
                // Readable with nothing to read: the device hung up.
                Some(0) => return Err(sys::not_connected()),
                Some(n) => return Ok(n),
                // Another reader got there first, or a spurious wake-up.
                None => continue,
            }
        }
    }

    pub(crate) fn write(&self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let deadline = self.write_timeout().map(|timeout| Instant::now() + timeout);
        let wake = &self.shared.write_wake;
        let started = wake.generation();
        loop {
            self.wait(libc::POLLOUT, wake, started, deadline)?;
            // SAFETY: the descriptor is open and `buf` is valid for `buf.len()` bytes.
            let n = unsafe { libc::write(self.fd(), buf.as_ptr().cast(), buf.len()) };
            if let Some(n) = finish(n)? {
                return Ok(n);
            }
        }
    }

    /// Discards buffered data, then wakes any read or write blocked in that
    /// direction with `ConnectionAborted`.
    pub(crate) fn purge(&self, what: Purge) -> io::Result<()> {
        self.port().purge(what)?;
        if matches!(what, Purge::Read | Purge::Both) {
            self.shared.read_wake.signal();
        }
        if matches!(what, Purge::Write | Purge::Both) {
            self.shared.write_wake.signal();
        }
        Ok(())
    }

    pub(crate) fn bytes_to_read(&self) -> io::Result<usize> {
        Ok(self.port().queue_lengths()?.0)
    }

    pub(crate) fn bytes_to_write(&self) -> io::Result<usize> {
        Ok(self.port().queue_lengths()?.1)
    }

    pub(crate) fn port(&self) -> &Port<Device> {
        &self.shared.port
    }

    pub(crate) fn handle(&self) -> BorrowedFd<'_> {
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
        sys::check_timeout(timeout)?;
        self.timeouts().read = timeout;
        Ok(())
    }

    pub(crate) fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        sys::check_timeout(timeout)?;
        self.timeouts().write = timeout;
        Ok(())
    }

    fn timeouts(&self) -> MutexGuard<'_, Timeouts> {
        // The guarded data is two `Copy` fields, so a poisoned lock is still consistent.
        self.shared
            .timeouts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn fd(&self) -> RawFd {
        self.port().raw()
    }

    /// Waits until the port is ready for `events`, a purge since `started`
    /// wakes `wake`, or `deadline` passes.
    fn wait(
        &self,
        events: libc::c_short,
        wake: &Wake,
        started: u64,
        deadline: Option<Instant>,
    ) -> io::Result<()> {
        loop {
            let timeout = match deadline {
                None => -1,
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    poll_millis(left)
                }
            };
            let ready = wait_ready(self.fd(), events, wake.fd(), timeout)?;
            if ready.wake {
                wake.drain();
                // A wake from a purge before this call started is stale.
                if wake.generation() != started {
                    return Err(io::Error::new(
                        io::ErrorKind::ConnectionAborted,
                        "serial I/O aborted by purge",
                    ));
                }
            }
            if ready.port_gone {
                return Err(sys::not_connected());
            }
            if ready.port {
                return Ok(());
            }
            // Timed out or woken by a stale purge: loop to check the deadline.
        }
    }
}

/// What one wait for the port and the wake pipe found. All `false` after a
/// timeout or a signal, so the caller loops and checks its deadline.
#[derive(Debug, Default)]
struct Ready {
    /// The port is ready for the events asked for.
    port: bool,
    /// The port hung up or failed.
    port_gone: bool,
    /// The wake pipe has a byte.
    wake: bool,
}

/// Waits until `port` is ready for `events` (`POLLIN` or `POLLOUT`), `wake`
/// is readable, or `timeout_ms` passes (-1 waits forever).
#[cfg(not(target_os = "macos"))]
fn wait_ready(
    port: RawFd,
    events: libc::c_short,
    wake: RawFd,
    timeout_ms: libc::c_int,
) -> io::Result<Ready> {
    let mut fds = [
        libc::pollfd {
            fd: port,
            events,
            revents: 0,
        },
        libc::pollfd {
            fd: wake,
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    // SAFETY: `fds` is a valid array of two pollfds.
    if unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout_ms) } == -1 {
        return interrupted_or(io::Error::last_os_error());
    }
    Ok(Ready {
        port: fds[0].revents & events != 0,
        port_gone: fds[0].revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0,
        wake: fds[1].revents != 0,
    })
}

/// The same with `select`: macOS's `poll` doesn't work on serial devices (its
/// manual says so). A hang-up shows as readable, and the read that follows
/// reports it.
#[cfg(target_os = "macos")]
fn wait_ready(
    port: RawFd,
    events: libc::c_short,
    wake: RawFd,
    timeout_ms: libc::c_int,
) -> io::Result<Ready> {
    let highest = port.max(wake);
    if highest as usize >= libc::FD_SETSIZE {
        return Err(io::Error::other(
            "the port's descriptor number is too high for select",
        ));
    }
    // SAFETY: all-zero fd_sets are empty; both descriptors are below FD_SETSIZE.
    let (mut readable, mut writable) = unsafe {
        let mut readable: libc::fd_set = std::mem::zeroed();
        let mut writable: libc::fd_set = std::mem::zeroed();
        if events & libc::POLLIN != 0 {
            libc::FD_SET(port, &mut readable);
        } else {
            libc::FD_SET(port, &mut writable);
        }
        libc::FD_SET(wake, &mut readable);
        (readable, writable)
    };
    let mut timeout = libc::timeval {
        tv_sec: (timeout_ms / 1000) as _,
        tv_usec: ((timeout_ms % 1000) * 1000) as _,
    };
    let timeout_ptr = if timeout_ms < 0 {
        std::ptr::null_mut()
    } else {
        &mut timeout
    };
    // SAFETY: both sets and the timeout are valid for the call.
    let n = unsafe {
        libc::select(
            highest + 1,
            &mut readable,
            &mut writable,
            std::ptr::null_mut(),
            timeout_ptr,
        )
    };
    if n == -1 {
        return interrupted_or(io::Error::last_os_error());
    }
    // SAFETY: the sets are valid and the descriptors below FD_SETSIZE.
    unsafe {
        Ok(Ready {
            port: libc::FD_ISSET(port, &readable) || libc::FD_ISSET(port, &writable),
            port_gone: false,
            wake: libc::FD_ISSET(wake, &readable),
        })
    }
}

/// A signal interrupting the wait isn't an error: report nothing ready, so the
/// caller waits again.
fn interrupted_or(err: io::Error) -> io::Result<Ready> {
    if err.kind() == io::ErrorKind::Interrupted {
        Ok(Ready::default())
    } else {
        Err(err)
    }
}

/// The result of a `read` or `write` call: `None` if it would have blocked.
fn finish(n: isize) -> io::Result<Option<usize>> {
    if n >= 0 {
        return Ok(Some(n as usize));
    }
    let err = io::Error::last_os_error();
    match err.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted => Ok(None),
        _ => Err(sys::map_io_error(err)),
    }
}

/// Whole milliseconds for `poll`, rounded up so a wait never ends early.
fn poll_millis(duration: Duration) -> libc::c_int {
    let ms = duration.as_nanos().div_ceil(1_000_000);
    ms.min(libc::c_int::MAX as u128) as libc::c_int
}

/// Wakes a blocked read or write. The generation counts purges, so a wait can
/// tell a purge that happened during it from one that happened before it.
#[derive(Debug)]
struct Wake {
    generation: AtomicU64,
    reader: OwnedFd,
    writer: OwnedFd,
}

impl Wake {
    fn new() -> io::Result<Self> {
        let mut fds = [0; 2];
        // SAFETY: `fds` has room for the two descriptors.
        if unsafe { libc::pipe(fds.as_mut_ptr()) } == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `pipe` just created both descriptors, and nothing else owns them.
        let (reader, writer) =
            unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        for fd in [&reader, &writer] {
            set_flags(fd.as_raw_fd())?;
        }
        Ok(Self {
            generation: AtomicU64::new(0),
            reader,
            writer,
        })
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    fn signal(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        // A full pipe already wakes the waiter, so a failed write is fine.
        // SAFETY: the descriptor is open and the byte is valid for the call.
        unsafe { libc::write(self.writer.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
    }

    fn drain(&self) {
        let mut buf = [0u8; 64];
        // SAFETY: the descriptor is open and `buf` is valid for its length.
        while unsafe { libc::read(self.reader.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) } > 0
        {
        }
    }

    fn fd(&self) -> RawFd {
        self.reader.as_raw_fd()
    }
}

/// Non-blocking, and closed on `exec`. `pipe2` would do both at once, but
/// macOS doesn't have it.
fn set_flags(fd: RawFd) -> io::Result<()> {
    // SAFETY: `fd` is open; F_GETFL and F_SETFL take and return plain flags.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags == -1
            || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) == -1
            || libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) == -1
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
