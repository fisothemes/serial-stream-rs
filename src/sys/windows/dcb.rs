//! Reads and writes the line settings in a Win32 `DCB`.
//!
//! `windows-sys` exposes the DCB flags as one raw `_bitfield` word, so the bit
//! positions below come from the C definition in `winbase.h`.

use super::OutputLines;
use crate::config::Direction;
use crate::sys::{LineSettings, Setting};
use crate::{BaudRate, DataBits, FlowControl, Parity, SerialConfig, StopBits};
use std::io;
use windows_sys::Win32::Devices::Communication::{
    DCB, EVENPARITY, MARKPARITY, NOPARITY, ODDPARITY, ONE5STOPBITS, ONESTOPBIT, SPACEPARITY,
    TWOSTOPBITS,
};

const F_BINARY: u32 = 1 << 0;
const F_PARITY: u32 = 1 << 1;
const F_OUTX_CTS_FLOW: u32 = 1 << 2;
const F_OUTX_DSR_FLOW: u32 = 1 << 3;
const F_DTR_CONTROL_SHIFT: u32 = 4; // 2 bits
const F_DSR_SENSITIVITY: u32 = 1 << 6;
const F_OUT_X: u32 = 1 << 8;
const F_IN_X: u32 = 1 << 9;
const F_ERROR_CHAR: u32 = 1 << 10;
const F_NULL: u32 = 1 << 11;
const F_RTS_CONTROL_SHIFT: u32 = 12; // 2 bits
const F_ABORT_ON_ERROR: u32 = 1 << 14;

const DTR_CONTROL_DISABLE: u32 = 0;
const DTR_CONTROL_ENABLE: u32 = 1;

const XON: i8 = 0x11;
const XOFF: i8 = 0x13;

/// The four `fRtsControl` modes. Which one applies depends on the direction
/// typestate and the flow control setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RtsControl {
    /// RTS held low.
    Disable = 0,
    /// RTS held high.
    Enable = 1,
    /// RTS/CTS hardware handshaking.
    Handshake = 2,
    /// RTS high only while bytes are being sent (RS-485 transmit enable).
    Toggle = 3,
}

impl RtsControl {
    pub(crate) fn from_level(level: bool) -> Self {
        if level { Self::Enable } else { Self::Disable }
    }

    fn from_bits(bits: u32) -> Self {
        match (bits >> F_RTS_CONTROL_SHIFT) & 0b11 {
            0 => Self::Disable,
            1 => Self::Enable,
            2 => Self::Handshake,
            _ => Self::Toggle,
        }
    }
}

/// Writes every setting from `config` into `dcb`, keeping the fields we don't
/// manage (buffer limits, event characters) as the driver reported them.
pub(crate) fn apply<P: AsRef<str>, D: Direction>(
    dcb: &mut DCB,
    config: &SerialConfig<P, D>,
    rts: RtsControl,
) {
    set(dcb, Setting::BaudRate(config.baud_rate()));
    set(dcb, Setting::DataBits(config.data_bits()));
    set(dcb, Setting::Parity(config.parity()));
    set(dcb, Setting::StopBits(config.stop_bits()));
    set(dcb, Setting::FlowControl(config.flow_control()));

    let bits = &mut dcb._bitfield;
    set_flag(bits, F_BINARY, true);
    set_flag(bits, F_OUTX_DSR_FLOW, false);
    set_flag(bits, F_DSR_SENSITIVITY, false);
    set_flag(bits, F_ERROR_CHAR, false);
    set_flag(bits, F_NULL, false);
    // When set, any line error stalls all I/O until `ClearCommError` is called.
    set_flag(bits, F_ABORT_ON_ERROR, false);
    let dtr = if config.dtr() {
        DTR_CONTROL_ENABLE
    } else {
        DTR_CONTROL_DISABLE
    };
    set_field(bits, F_DTR_CONTROL_SHIFT, dtr);
    set_rts_control(dcb, rts);
}

/// Changes one setting in `dcb`.
///
/// Changing flow control also moves RTS: hardware flow control hands it to
/// the driver, and leaving hardware flow control returns it, held high. The
/// RS-485 toggle and manual levels are left alone otherwise.
pub(crate) fn set(dcb: &mut DCB, setting: Setting) {
    match setting {
        Setting::BaudRate(rate) => dcb.BaudRate = rate.as_u32(),
        Setting::DataBits(bits) => dcb.ByteSize = u8::from(bits),
        Setting::Parity(parity) => {
            dcb.Parity = match parity {
                Parity::None => NOPARITY,
                Parity::Odd => ODDPARITY,
                Parity::Even => EVENPARITY,
                Parity::Mark => MARKPARITY,
                Parity::Space => SPACEPARITY,
            };
            set_flag(&mut dcb._bitfield, F_PARITY, parity != Parity::None);
        }
        Setting::StopBits(stop) => {
            dcb.StopBits = match stop {
                StopBits::One => ONESTOPBIT,
                StopBits::OnePointFive => ONE5STOPBITS,
                StopBits::Two => TWOSTOPBITS,
            };
        }
        Setting::FlowControl(flow) => {
            let hardware = flow == FlowControl::Hardware;
            let software = flow == FlowControl::Software;
            set_flag(&mut dcb._bitfield, F_OUTX_CTS_FLOW, hardware);
            set_flag(&mut dcb._bitfield, F_OUT_X, software);
            set_flag(&mut dcb._bitfield, F_IN_X, software);
            if software {
                dcb.XonChar = XON;
                dcb.XoffChar = XOFF;
            }
            if hardware {
                set_rts_control(dcb, RtsControl::Handshake);
            } else if rts_control(dcb) == RtsControl::Handshake {
                set_rts_control(dcb, RtsControl::Enable);
            }
        }
    }
}

/// Reads the line settings back out of `dcb`.
pub(crate) fn read(dcb: &DCB) -> io::Result<LineSettings> {
    let unknown = |what: &str| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the driver reported an unknown {what}"),
        )
    };
    let bits = dcb._bitfield;
    Ok(LineSettings {
        baud_rate: BaudRate::new(dcb.BaudRate),
        data_bits: DataBits::try_from(dcb.ByteSize).map_err(|_| unknown("data bits value"))?,
        parity: match dcb.Parity {
            NOPARITY => Parity::None,
            ODDPARITY => Parity::Odd,
            EVENPARITY => Parity::Even,
            MARKPARITY => Parity::Mark,
            SPACEPARITY => Parity::Space,
            _ => return Err(unknown("parity")),
        },
        stop_bits: match dcb.StopBits {
            ONESTOPBIT => StopBits::One,
            ONE5STOPBITS => StopBits::OnePointFive,
            TWOSTOPBITS => StopBits::Two,
            _ => return Err(unknown("stop bits value")),
        },
        flow_control: if bits & F_OUTX_CTS_FLOW != 0 {
            FlowControl::Hardware
        } else if bits & (F_OUT_X | F_IN_X) != 0 {
            FlowControl::Software
        } else {
            FlowControl::None
        },
    })
}

/// Puts DTR and RTS back to their last-set levels, because the stored settings
/// don't follow levels set with `EscapeCommFunction`. RTS is only touched
/// while it's under manual control; in hardware flow control and RS-485 mode
/// the driver owns it.
pub(crate) fn restore_lines(dcb: &mut DCB, lines: OutputLines) {
    let dtr = if lines.dtr {
        DTR_CONTROL_ENABLE
    } else {
        DTR_CONTROL_DISABLE
    };
    set_field(&mut dcb._bitfield, F_DTR_CONTROL_SHIFT, dtr);
    if matches!(rts_control(dcb), RtsControl::Enable | RtsControl::Disable) {
        set_rts_control(dcb, RtsControl::from_level(lines.rts));
    }
}

pub(crate) fn rts_control(dcb: &DCB) -> RtsControl {
    RtsControl::from_bits(dcb._bitfield)
}

/// Changes only the RTS mode of an existing `DCB`.
pub(crate) fn set_rts_control(dcb: &mut DCB, rts: RtsControl) {
    set_field(&mut dcb._bitfield, F_RTS_CONTROL_SHIFT, rts as u32);
}

fn set_flag(bits: &mut u32, mask: u32, on: bool) {
    if on { *bits |= mask } else { *bits &= !mask }
}

/// Sets a 2-bit field.
fn set_field(bits: &mut u32, shift: u32, value: u32) {
    *bits = (*bits & !(0b11 << shift)) | ((value & 0b11) << shift);
}
