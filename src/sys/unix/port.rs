//! An open port: its file descriptor, plus everything except reading and
//! writing data.

use super::icount::Counters;
use super::{rs485, termios};
use crate::config::{Direction, DirectionKind, SerialConfig};
use crate::sys::check;
use crate::sys::{LineSettings, Setting};
use crate::{AutoHalfDuplex, FlowControl, LineChange, ModemStatus, Purge};
use std::fs::OpenOptions;
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How often a line-change wait checks the driver's counters.
const LINE_POLL: Duration = Duration::from_millis(10);

/// Opens and configures the port. The descriptor is non-blocking: the streams
/// wait for it with `poll`.
pub(crate) fn open<P: AsRef<str>, D: Direction>(
    config: &SerialConfig<P, D>,
) -> io::Result<Port<Device>> {
    crate::sys::check_config(config)?;
    check_direction(config)?;
    let mut port = Port {
        io: open_exclusive(config.port().as_str())?,
        line_events: Mutex::new(None),
        flow_control: Mutex::new(config.flow_control()),
    };

    let mut termios = termios::get(port.raw())?;
    termios::make_raw(&mut termios);
    for setting in crate::sys::settings_of(config) {
        termios::set(&mut termios, setting)?;
    }
    termios::put(port.raw(), &termios)?;
    crate::sys::check_applied_config(config, &port.line_settings()?)?;

    // Opening raises DTR and RTS; lower whichever the config wants low.
    // Pseudo-terminals, such as socat's virtual pairs, have no modem lines and
    // refuse; carry on without them, as pyserial does.
    // Hardware flow control and RS-485 mode drive RTS themselves.
    let auto_half = match config.mode().kind() {
        DirectionKind::AutoHalf(settings) => Some(settings),
        _ => None,
    };
    let rts_is_driven = config.flow_control() == FlowControl::Hardware || auto_half.is_some();
    for (line, level) in [
        (libc::TIOCM_DTR, config.dtr()),
        (libc::TIOCM_RTS, config.rts()),
    ] {
        if line == libc::TIOCM_RTS && rts_is_driven {
            continue;
        }
        match port.set_modem_lines(line, level) {
            Err(err) if err.kind() == io::ErrorKind::Unsupported => {}
            result => result?,
        }
    }
    if let Some(settings) = auto_half {
        rs485::enable(port.raw(), settings)?;
    }
    // Drop anything the driver buffered before we opened the port, as pyserial does.
    port.purge(Purge::Both)?;
    // Start watching line events now, so changes between two waits are seen by
    // the next one, as on Windows. Best effort: a port with no modem lines
    // still opens, and only `wait_line_change` fails on it.
    let seen = port.line_state().ok();
    *port
        .line_events
        .get_mut()
        .unwrap_or_else(PoisonError::into_inner) = seen;
    Ok(port)
}

/// Opens the device so that no other program can open it while we have it,
/// matching Windows, where a port opens once at a time.
fn open_exclusive(path: &str) -> io::Result<Device> {
    let busy = || {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{path} is open in another program"),
        )
    };
    // O_NOCTTY: the port must not become this process's controlling terminal.
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
        .open(path)
        .map_err(|err| match err.raw_os_error() {
            // Another program opened it with TIOCEXCL, as we do below.
            Some(libc::EBUSY) => busy(),
            Some(libc::EACCES) => io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "no permission to open {path}; add your user to the group that owns it \
                     (usually dialout), then log in again"
                ),
            ),
            _ => err,
        })?;
    let fd = Device(OwnedFd::from(file));

    // Two locks: flock stops programs that check for it (pyserial with
    // `exclusive=True`, other instances of this crate), and TIOCEXCL makes the
    // kernel refuse any later open except by root.
    // SAFETY: `fd` is open.
    if unsafe { libc::flock(fd.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let err = io::Error::last_os_error();
        return Err(match err.raw_os_error() {
            Some(libc::EWOULDBLOCK) => busy(),
            _ => err,
        });
    }
    // SAFETY: `fd` is open; TIOCEXCL takes no argument.
    check(unsafe { libc::ioctl(fd.as_raw_fd(), libc::TIOCEXCL as _) })?;
    Ok(fd)
}

/// The port's descriptor.
///
/// It's non-blocking while open, but closing a non-blocking terminal on macOS
/// and the BSDs throws away output the driver hasn't sent yet. So the drop
/// makes it blocking first, and the close waits for queued bytes to go out,
/// as closing a `TcpStream` does.
#[derive(Debug)]
pub(crate) struct Device(OwnedFd);

impl Drop for Device {
    fn drop(&mut self) {
        let fd = self.0.as_raw_fd();
        // Best effort: if this fails, the close only loses unsent bytes.
        // SAFETY: `fd` is open; F_GETFL and F_SETFL take and return plain flags.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags != -1 {
                libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK);
            }
        }
    }
}

impl AsRawFd for Device {
    fn as_raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
}

impl AsFd for Device {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

fn check_direction<P: AsRef<str>, D: Direction>(config: &SerialConfig<P, D>) -> io::Result<()> {
    let hardware_flow = config.flow_control() == FlowControl::Hardware;
    match config.mode().kind() {
        DirectionKind::Full => Ok(()),
        _ if hardware_flow => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "hardware flow control uses RTS, so it can't be combined with half-duplex mode",
        )),
        DirectionKind::Half | DirectionKind::AutoHalf(_) => Ok(()),
    }
}

/// An open port. `H` owns the descriptor.
#[derive(Debug)]
pub(crate) struct Port<H> {
    io: H,
    /// The line state the last wait returned, or the one at the open. Held
    /// for the length of a wait, so a second wait queues behind the first, as
    /// on Windows. `None` if it couldn't be read at the open.
    line_events: Mutex<Option<LineState>>,
    /// The flow control asked for. macOS applies it but `tcgetattr` never
    /// reports it, so a settings change would turn it off without this.
    flow_control: Mutex<FlowControl>,
}

/// What a line-change wait compares.
#[derive(Debug, Clone, Copy)]
struct LineState {
    /// The driver's event counts, if it keeps them.
    counters: Option<Counters>,
    lines: ModemStatus,
}

impl LineState {
    /// Whether a modem line changed or a break arrived since `earlier`.
    ///
    /// Counts catch a line that went up and back down between two checks,
    /// but the PC UART driver only counts while hardware flow control is on
    /// or carrier detect is watched, so the levels are compared as well.
    fn changed_since(&self, earlier: &Self) -> bool {
        self.lines != earlier.lines
            || match (self.counters, earlier.counters) {
                (Some(now), Some(before)) => now.changed_since(&before),
                _ => false,
            }
    }

    fn break_since(&self, earlier: &Self) -> bool {
        match (self.counters, earlier.counters) {
            (Some(now), Some(before)) => now.break_since(&before),
            _ => false,
        }
    }
}

/// Ends a [`Port::wait_line_change`] from another thread. The wait checks it
/// every 10 ms.
pub(crate) struct Cancel(AtomicBool);

impl Cancel {
    // Only the tokio stream cancels waits.
    #[cfg_attr(not(feature = "tokio"), allow(dead_code))]
    pub(crate) fn new() -> io::Result<Self> {
        Ok(Self(AtomicBool::new(false)))
    }

    #[cfg_attr(not(feature = "tokio"), allow(dead_code))]
    pub(crate) fn signal(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    fn is_signalled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

impl<H: AsRawFd> Port<H> {
    /// Hands the descriptor to a different owner, keeping the shared state.
    // Only the tokio stream wraps the descriptor.
    #[cfg_attr(not(feature = "tokio"), allow(dead_code))]
    pub(crate) fn map_io<G>(self, change: impl FnOnce(H) -> io::Result<G>) -> io::Result<Port<G>> {
        Ok(Port {
            io: change(self.io)?,
            line_events: self.line_events,
            flow_control: self.flow_control,
        })
    }

    /// Whatever owns the descriptor.
    #[cfg_attr(not(feature = "tokio"), allow(dead_code))]
    pub(crate) fn io(&self) -> &H {
        &self.io
    }

    pub(crate) fn raw(&self) -> RawFd {
        self.io.as_raw_fd()
    }

    pub(crate) fn handle(&self) -> BorrowedFd<'_> {
        // SAFETY: the descriptor stays open for as long as `self.io`, which
        // this borrow keeps alive.
        unsafe { BorrowedFd::borrow_raw(self.raw()) }
    }

    pub(crate) fn purge(&self, what: Purge) -> io::Result<()> {
        let queue = match what {
            Purge::Read => libc::TCIFLUSH,
            Purge::Write => libc::TCOFLUSH,
            Purge::Both => libc::TCIOFLUSH,
        };
        // SAFETY: the descriptor is open.
        check(unsafe { libc::tcflush(self.raw(), queue) })?;
        Ok(())
    }

    /// Bytes waiting in the driver's receive and transmit queues.
    pub(crate) fn queue_lengths(&self) -> io::Result<(usize, usize)> {
        let (mut input, mut output): (libc::c_int, libc::c_int) = (0, 0);
        // SAFETY: the descriptor is open and both out pointers are valid.
        check(unsafe { libc::ioctl(self.raw(), libc::FIONREAD, &mut input) })?;
        check(unsafe { libc::ioctl(self.raw(), libc::TIOCOUTQ, &mut output) })?;
        Ok((input as usize, output as usize))
    }

    /// Blocks until the driver reports its transmit buffer empty.
    ///
    /// USB adapters may report empty before the last bit has left the wire.
    pub(crate) fn flush_hardware(&self) -> io::Result<()> {
        loop {
            // SAFETY: the descriptor is open.
            match check(unsafe { libc::tcdrain(self.raw()) }) {
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                result => return result.map(drop),
            }
        }
    }

    pub(crate) fn line_settings(&self) -> io::Result<LineSettings> {
        let mut settings = termios::read(&termios::get(self.raw())?)?;
        // macOS doesn't report flow control, so report what was asked for.
        if cfg!(target_os = "macos") {
            settings.flow_control = *self.flow_control();
        }
        Ok(settings)
    }

    pub(crate) fn set_line_setting(&self, setting: Setting) -> io::Result<()> {
        // Unlike Windows, changing settings leaves DTR and RTS alone.
        let mut flow_control = self.flow_control();
        let mut termios = termios::get(self.raw())?;
        termios::set(&mut termios, Setting::FlowControl(*flow_control))?;
        termios::set(&mut termios, setting)?;
        termios::put(self.raw(), &termios)?;
        if let Setting::FlowControl(flow) = setting {
            *flow_control = flow;
        }
        Ok(())
    }

    fn flow_control(&self) -> MutexGuard<'_, FlowControl> {
        // A plain `Copy` value, so a poisoned lock is still consistent.
        self.flow_control
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn set_dtr(&self, level: bool) -> io::Result<()> {
        self.set_modem_lines(libc::TIOCM_DTR, level)
    }

    /// Drives RTS by hand, if hardware flow control isn't using it.
    pub(crate) fn set_rts(&self, level: bool) -> io::Result<()> {
        if *self.flow_control() == FlowControl::Hardware {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "RTS is driven by hardware flow control; turn flow control off to set it",
            ));
        }
        self.set_modem_lines(libc::TIOCM_RTS, level)
    }

    /// Hands RTS to the driver's RS-485 mode, with the default settings: no
    /// delays, RTS high while sending.
    pub(crate) fn enable_auto_rts(&self) -> io::Result<()> {
        rs485::enable(self.raw(), &AutoHalfDuplex::default())
    }

    /// Takes RTS back from the driver, starting low.
    pub(crate) fn disable_auto_rts(&self) -> io::Result<()> {
        rs485::disable(self.raw())?;
        match self.set_modem_lines(libc::TIOCM_RTS, false) {
            Err(err) if err.kind() == io::ErrorKind::Unsupported => Ok(()),
            result => result,
        }
    }

    pub(crate) fn set_break(&self, on: bool) -> io::Result<()> {
        let request = if on { libc::TIOCSBRK } else { libc::TIOCCBRK };
        // SAFETY: the descriptor is open; neither request takes an argument.
        check(unsafe { libc::ioctl(self.raw(), request as _) })?;
        Ok(())
    }

    pub(crate) fn modem_status(&self) -> io::Result<ModemStatus> {
        let mut bits: libc::c_int = 0;
        // SAFETY: the descriptor is open and `bits` is a valid out pointer.
        check(unsafe { libc::ioctl(self.raw(), libc::TIOCMGET, &mut bits) })
            .map_err(no_modem_lines)?;
        Ok(ModemStatus {
            cts: bits & libc::TIOCM_CTS != 0,
            dsr: bits & libc::TIOCM_DSR != 0,
            ri: bits & libc::TIOCM_RI != 0,
            cd: bits & libc::TIOCM_CD != 0,
        })
    }

    /// Waits until a modem line changed or a break arrived since the last
    /// wait (or the open), then reads the current state.
    ///
    /// Linux can't wait for line changes with a timeout or be woken from
    /// another thread, so this checks the lines every 10 ms.
    ///
    /// `timeout` ends the wait with `TimedOut`, and `cancel` ends it with
    /// `Interrupted`.
    pub(crate) fn wait_line_change(
        &self,
        timeout: Option<Duration>,
        cancel: Option<&Cancel>,
    ) -> io::Result<LineChange> {
        let mut seen = self
            .line_events
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let deadline = timeout.map(|timeout| Instant::now() + timeout);
        loop {
            let now = self.line_state()?;
            match *seen {
                Some(before) if now.changed_since(&before) => {
                    *seen = Some(now);
                    return Ok(LineChange {
                        modem_status: now.lines,
                        break_received: now.break_since(&before),
                    });
                }
                Some(_) => {}
                // The open couldn't read the counts; start from here.
                None => *seen = Some(now),
            }

            if cancel.is_some_and(Cancel::is_signalled) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let pause = match deadline {
                None => LINE_POLL,
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    left.min(LINE_POLL)
                }
            };
            thread::sleep(pause);
        }
    }

    /// The lines, plus the driver's event counts if it keeps them.
    fn line_state(&self) -> io::Result<LineState> {
        Ok(LineState {
            counters: Counters::read(self.raw()).ok(),
            lines: self.modem_status()?,
        })
    }

    /// Raises or lowers the modem output lines in `mask`.
    fn set_modem_lines(&self, mask: libc::c_int, level: bool) -> io::Result<()> {
        let request = if level {
            libc::TIOCMBIS
        } else {
            libc::TIOCMBIC
        };
        // SAFETY: the descriptor is open and `mask` is valid for the call.
        check(unsafe { libc::ioctl(self.raw(), request as _, &mask) }).map_err(no_modem_lines)?;
        Ok(())
    }
}

/// Pseudo-terminals, such as socat's virtual pairs, refuse modem-line calls.
fn no_modem_lines(err: io::Error) -> io::Error {
    match err.raw_os_error() {
        Some(libc::ENOTTY | libc::EINVAL) => {
            io::Error::new(io::ErrorKind::Unsupported, "this port has no modem lines")
        }
        _ => err,
    }
}
