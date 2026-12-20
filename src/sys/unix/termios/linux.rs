//! Line settings through Linux's `termios2`, which takes any baud rate as a
//! number instead of a fixed list of speeds.

use crate::sys::check;
use crate::sys::{LineSettings, Setting};
use crate::{BaudRate, DataBits, FlowControl, Parity, StopBits};
use libc::termios2;
use std::io;
use std::os::fd::RawFd;

/// XON and XOFF, the usual software flow-control bytes.
const XON: u8 = 0x11;
const XOFF: u8 = 0x13;

pub(crate) fn get(fd: RawFd) -> io::Result<termios2> {
    // SAFETY: an all-zero termios2 is valid; the ioctl fills it in.
    let mut termios: termios2 = unsafe { std::mem::zeroed() };
    // SAFETY: `fd` is open and `termios` is a valid out pointer.
    check(unsafe { libc::ioctl(fd, libc::TCGETS2, &mut termios) })?;
    Ok(termios)
}

/// Applies the settings at once, without waiting for output to drain.
pub(crate) fn put(fd: RawFd, termios: &termios2) -> io::Result<()> {
    // SAFETY: `fd` is open and `termios` is valid for the call.
    check(unsafe { libc::ioctl(fd, libc::TCSETS2, termios) })?;
    Ok(())
}

/// Raw mode: bytes pass through unchanged, with no line editing, echo,
/// signals or newline translation.
pub(crate) fn make_raw(termios: &mut termios2) {
    termios.c_iflag &= !(libc::IGNBRK
        | libc::BRKINT
        | libc::PARMRK
        | libc::ISTRIP
        | libc::INLCR
        | libc::IGNCR
        | libc::ICRNL
        | libc::INPCK);
    termios.c_oflag &= !libc::OPOST;
    termios.c_lflag &= !(libc::ECHO | libc::ECHONL | libc::ICANON | libc::ISIG | libc::IEXTEN);
    // Ignore the carrier-detect line, so a missing CD neither blocks the open
    // nor hangs up the port; and turn the receiver on.
    termios.c_cflag |= libc::CLOCAL | libc::CREAD;
    // The descriptor is non-blocking, and the streams wait with `poll`. With
    // VMIN 1, a read with nothing waiting fails with EAGAIN; with VMIN 0 it
    // would return 0 bytes, which means the device hung up.
    termios.c_cc[libc::VMIN] = 1;
    termios.c_cc[libc::VTIME] = 0;
}

pub(crate) fn set(termios: &mut termios2, setting: Setting) -> io::Result<()> {
    match setting {
        Setting::BaudRate(baud) => {
            // BOTHER: the speed is the number in c_ospeed. With the input
            // speed bits clear, input runs at the same speed.
            termios.c_cflag &= !(libc::CBAUD | libc::CIBAUD);
            termios.c_cflag |= libc::BOTHER;
            termios.c_ospeed = baud.as_u32();
            termios.c_ispeed = baud.as_u32();
        }
        Setting::DataBits(bits) => {
            termios.c_cflag &= !libc::CSIZE;
            termios.c_cflag |= match bits {
                DataBits::Five => libc::CS5,
                DataBits::Six => libc::CS6,
                DataBits::Seven => libc::CS7,
                DataBits::Eight => libc::CS8,
            };
        }
        Setting::Parity(parity) => {
            termios.c_cflag &= !(libc::PARENB | libc::PARODD | libc::CMSPAR);
            termios.c_cflag |= match parity {
                Parity::None => 0,
                Parity::Even => libc::PARENB,
                Parity::Odd => libc::PARENB | libc::PARODD,
                Parity::Mark => libc::PARENB | libc::CMSPAR | libc::PARODD,
                Parity::Space => libc::PARENB | libc::CMSPAR,
            };
        }
        // With 5 data bits, the "two stop bits" flag sends 1.5. The caller has
        // already checked the pair, so 1.5 here always comes with 5 data bits.
        Setting::StopBits(stop_bits) => match stop_bits {
            StopBits::One => termios.c_cflag &= !libc::CSTOPB,
            StopBits::Two | StopBits::OnePointFive => termios.c_cflag |= libc::CSTOPB,
        },
        Setting::FlowControl(flow) => {
            termios.c_cflag &= !libc::CRTSCTS;
            termios.c_iflag &= !(libc::IXON | libc::IXOFF | libc::IXANY);
            match flow {
                FlowControl::None => {}
                FlowControl::Hardware => termios.c_cflag |= libc::CRTSCTS,
                FlowControl::Software => {
                    termios.c_iflag |= libc::IXON | libc::IXOFF;
                    termios.c_cc[libc::VSTART] = XON;
                    termios.c_cc[libc::VSTOP] = XOFF;
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn read(termios: &termios2) -> io::Result<LineSettings> {
    let cflag = termios.c_cflag;
    let data_bits = match cflag & libc::CSIZE {
        libc::CS5 => DataBits::Five,
        libc::CS6 => DataBits::Six,
        libc::CS7 => DataBits::Seven,
        _ => DataBits::Eight,
    };
    let parity = if cflag & libc::PARENB == 0 {
        Parity::None
    } else {
        match (cflag & libc::CMSPAR != 0, cflag & libc::PARODD != 0) {
            (false, false) => Parity::Even,
            (false, true) => Parity::Odd,
            (true, true) => Parity::Mark,
            (true, false) => Parity::Space,
        }
    };
    let stop_bits = match (cflag & libc::CSTOPB != 0, data_bits) {
        (false, _) => StopBits::One,
        (true, DataBits::Five) => StopBits::OnePointFive,
        (true, _) => StopBits::Two,
    };
    let flow_control = if hardware_flow(termios) {
        FlowControl::Hardware
    } else if termios.c_iflag & libc::IXON != 0 {
        FlowControl::Software
    } else {
        FlowControl::None
    };
    Ok(LineSettings {
        // TCGETS2 reports the speed the driver actually chose.
        baud_rate: BaudRate::new(termios.c_ospeed),
        data_bits,
        parity,
        stop_bits,
        flow_control,
    })
}

pub(crate) fn hardware_flow(termios: &termios2) -> bool {
    termios.c_cflag & libc::CRTSCTS != 0
}
