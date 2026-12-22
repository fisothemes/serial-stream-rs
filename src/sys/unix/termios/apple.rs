//! Line settings on macOS: the standard termios calls, plus Apple's
//! `IOSSIOSPEED` call for the speed, which takes any baud rate the driver
//! accepts. `tcsetattr` itself only takes the classic speeds there, so it
//! always gets a classic speed first, as serial2 does.

use crate::sys::check;
use crate::sys::{LineSettings, Setting};
use crate::{BaudRate, DataBits, FlowControl, Parity, StopBits};
use libc::termios;
use std::io;
use std::os::fd::RawFd;

/// XON and XOFF, the usual software flow-control bytes.
const XON: u8 = 0x11;
const XOFF: u8 = 0x13;

/// `_IOW('T', 2, speed_t)` from `<IOKit/serial/ioss.h>`. `libc` doesn't
/// define it.
const IOSSIOSPEED: libc::c_ulong = 0x8008_5402;

/// Speeds `tcsetattr` accepts on every Mac, replaced right after.
const CLASSIC_SPEEDS: [libc::speed_t; 2] = [19200, 9600];

pub(crate) fn get(fd: RawFd) -> io::Result<termios> {
    // SAFETY: an all-zero termios is valid; `tcgetattr` fills it in.
    let mut termios: termios = unsafe { std::mem::zeroed() };
    // SAFETY: `fd` is open and `termios` is a valid out pointer.
    check(unsafe { libc::tcgetattr(fd, &mut termios) })?;
    Ok(termios)
}

/// Applies the settings at once, without waiting for output to drain.
///
/// Some drivers (FTDI's, at least) ignore flow control being turned off
/// unless the speed changes in the same call. Two different classic speeds
/// make sure one call changes it, whatever the speed was before.
pub(crate) fn put(fd: RawFd, termios: &termios) -> io::Result<()> {
    let speed = termios.c_ospeed;
    for classic_speed in CLASSIC_SPEEDS {
        let mut classic = *termios;
        classic.c_ispeed = classic_speed;
        classic.c_ospeed = classic_speed;
        // SAFETY: `fd` is open and `classic` is valid for the call.
        check(unsafe { libc::tcsetattr(fd, libc::TCSANOW, &classic) })?;
    }
    // SAFETY: `fd` is open and `speed` is a valid `speed_t`.
    check(unsafe { libc::ioctl(fd, IOSSIOSPEED, &speed) })?;
    Ok(())
}

/// Raw mode: bytes pass through unchanged, with no line editing, echo,
/// signals or newline translation.
pub(crate) fn make_raw(termios: &mut termios) {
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
    // The descriptor is non-blocking, and the streams wait with `select`.
    // With VMIN 1, a read with nothing waiting fails with EAGAIN; with VMIN 0
    // it would return 0 bytes, which means the device hung up.
    termios.c_cc[libc::VMIN] = 1;
    termios.c_cc[libc::VTIME] = 0;
}

pub(crate) fn set(termios: &mut termios, setting: Setting) -> io::Result<()> {
    match setting {
        // BSD speeds are plain numbers; `put` hands this one to IOSSIOSPEED.
        Setting::BaudRate(baud) => {
            termios.c_ispeed = libc::speed_t::from(baud.as_u32());
            termios.c_ospeed = libc::speed_t::from(baud.as_u32());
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
            termios.c_cflag &= !(libc::PARENB | libc::PARODD);
            termios.c_cflag |= match parity {
                Parity::None => 0,
                Parity::Even => libc::PARENB,
                Parity::Odd => libc::PARENB | libc::PARODD,
                Parity::Mark | Parity::Space => {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        "macOS has no mark or space parity",
                    ));
                }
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

pub(crate) fn read(termios: &termios) -> io::Result<LineSettings> {
    let cflag = termios.c_cflag;
    let data_bits = match cflag & libc::CSIZE {
        libc::CS5 => DataBits::Five,
        libc::CS6 => DataBits::Six,
        libc::CS7 => DataBits::Seven,
        _ => DataBits::Eight,
    };
    let parity = match (cflag & libc::PARENB != 0, cflag & libc::PARODD != 0) {
        (false, _) => Parity::None,
        (true, false) => Parity::Even,
        (true, true) => Parity::Odd,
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
        baud_rate: BaudRate::new(u32::try_from(termios.c_ospeed).unwrap_or(u32::MAX)),
        data_bits,
        parity,
        stop_bits,
        flow_control,
    })
}

fn hardware_flow(termios: &termios) -> bool {
    termios.c_cflag & libc::CRTSCTS != 0
}
