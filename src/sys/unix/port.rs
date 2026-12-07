//! An open port: its file descriptor, plus everything except reading and
//! writing data.

use super::termios;
use crate::config::{Direction, DirectionKind, SerialConfig};
use crate::sys::check;
use crate::sys::{LineSettings, Setting};
use crate::{FlowControl, LineChange, ModemStatus, Purge};
use std::fs::OpenOptions;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

/// Opens and configures the port. The descriptor is non-blocking: the streams
/// wait for it with `poll`.
pub(crate) fn open<P: AsRef<str>, D: Direction>(
    config: &SerialConfig<P, D>,
) -> io::Result<Port<OwnedFd>> {
    check_direction(config)?;
    let port = Port {
        io: open_exclusive(config.port().as_str())?,
    };

    let mut termios = termios::get(port.raw())?;
    termios::make_raw(&mut termios);
    for setting in [
        Setting::BaudRate(config.baud_rate()),
        Setting::DataBits(config.data_bits()),
        Setting::Parity(config.parity()),
        Setting::StopBits(config.stop_bits()),
        Setting::FlowControl(config.flow_control()),
    ] {
        termios::set(&mut termios, setting)?;
    }
    termios::put(port.raw(), &termios)?;

    // Opening raises DTR and RTS; lower whichever the config wants low.
    // Pseudo-terminals, such as socat's virtual pairs, have no modem lines and
    // refuse; carry on without them, as pyserial does.
    let hardware_flow = config.flow_control() == FlowControl::Hardware;
    for (line, level) in [
        (libc::TIOCM_DTR, config.dtr()),
        (libc::TIOCM_RTS, config.rts()),
    ] {
        // Hardware flow control drives RTS itself.
        if line == libc::TIOCM_RTS && hardware_flow {
            continue;
        }
        match port.set_modem_lines(line, level) {
            Err(err) if matches!(err.raw_os_error(), Some(libc::ENOTTY | libc::EINVAL)) => {}
            result => result?,
        }
    }
    // Drop anything the driver buffered before we opened the port, as pyserial does.
    port.purge(Purge::Both)?;
    Ok(port)
}

/// Opens the device so that no other program can open it while we have it,
/// matching Windows, where a port opens once at a time.
fn open_exclusive(path: &str) -> io::Result<OwnedFd> {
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
            _ => err,
        })?;
    let fd = OwnedFd::from(file);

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
    check(unsafe { libc::ioctl(fd.as_raw_fd(), libc::TIOCEXCL) })?;
    Ok(fd)
}

fn check_direction<P: AsRef<str>, D: Direction>(config: &SerialConfig<P, D>) -> io::Result<()> {
    let hardware_flow = config.flow_control() == FlowControl::Hardware;
    match config.mode().kind() {
        DirectionKind::Full => Ok(()),
        _ if hardware_flow => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "hardware flow control uses RTS, so it can't be combined with half-duplex mode",
        )),
        DirectionKind::Half => Ok(()),
        DirectionKind::AutoHalf(_) => Err(not_yet("RS-485 mode")),
    }
}

/// An open port. `H` owns the descriptor.
#[derive(Debug)]
pub(crate) struct Port<H> {
    io: H,
}

/// Ends a line-change wait from another task. Line-change waits aren't
/// written for Linux yet, so there is nothing to end.
pub(crate) struct Cancel;

// Only the tokio stream cancels waits.
#[cfg_attr(not(feature = "tokio"), allow(dead_code))]
impl Cancel {
    pub(crate) fn new() -> io::Result<Self> {
        Ok(Self)
    }

    pub(crate) fn signal(&self) {}
}

impl<H: AsRawFd> Port<H> {
    pub(crate) fn raw(&self) -> RawFd {
        self.io.as_raw_fd()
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
        termios::read(&termios::get(self.raw())?)
    }

    pub(crate) fn set_line_setting(&self, setting: Setting) -> io::Result<()> {
        // Unlike Windows, changing settings leaves DTR and RTS alone.
        let mut termios = termios::get(self.raw())?;
        termios::set(&mut termios, setting)?;
        termios::put(self.raw(), &termios)
    }

    pub(crate) fn set_dtr(&self, level: bool) -> io::Result<()> {
        self.set_modem_lines(libc::TIOCM_DTR, level)
    }

    /// Drives RTS by hand, if hardware flow control isn't using it.
    pub(crate) fn set_rts(&self, level: bool) -> io::Result<()> {
        if termios::hardware_flow(&termios::get(self.raw())?) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "RTS is driven by hardware flow control; turn flow control off to set it",
            ));
        }
        self.set_modem_lines(libc::TIOCM_RTS, level)
    }

    pub(crate) fn enable_auto_rts(&self) -> io::Result<()> {
        Err(not_yet("RS-485 mode"))
    }

    pub(crate) fn disable_auto_rts(&self) -> io::Result<()> {
        Err(not_yet("RS-485 mode"))
    }

    pub(crate) fn set_break(&self, on: bool) -> io::Result<()> {
        let request = if on { libc::TIOCSBRK } else { libc::TIOCCBRK };
        // SAFETY: the descriptor is open; neither request takes an argument.
        check(unsafe { libc::ioctl(self.raw(), request) })?;
        Ok(())
    }

    pub(crate) fn modem_status(&self) -> io::Result<ModemStatus> {
        let mut bits: libc::c_int = 0;
        // SAFETY: the descriptor is open and `bits` is a valid out pointer.
        check(unsafe { libc::ioctl(self.raw(), libc::TIOCMGET, &mut bits) })?;
        Ok(ModemStatus {
            cts: bits & libc::TIOCM_CTS != 0,
            dsr: bits & libc::TIOCM_DSR != 0,
            ri: bits & libc::TIOCM_RI != 0,
            cd: bits & libc::TIOCM_CD != 0,
        })
    }

    pub(crate) fn wait_line_change(
        &self,
        _timeout: Option<Duration>,
        _cancel: Option<&Cancel>,
    ) -> io::Result<LineChange> {
        Err(not_yet("waiting for line changes"))
    }

    /// Raises or lowers the modem output lines in `mask`.
    fn set_modem_lines(&self, mask: libc::c_int, level: bool) -> io::Result<()> {
        let request = if level {
            libc::TIOCMBIS
        } else {
            libc::TIOCMBIC
        };
        // SAFETY: the descriptor is open and `mask` is valid for the call.
        check(unsafe { libc::ioctl(self.raw(), request, &mask) })?;
        Ok(())
    }
}

/// For features the Linux backend doesn't have yet.
fn not_yet(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!("{what} is not supported on Linux yet"),
    )
}
