//! Maps a `SerialConfig` onto a Win32 `DCB`.
//!
//! `windows-sys` exposes the DCB flags as one raw `_bitfield` word, so the bit
//! positions below come from the C definition in `winbase.h`.

use crate::config::Direction;
use crate::{DataBits, FlowControl, Parity, SerialConfig, StopBits};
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
}

/// Writes every setting from `config` into `dcb`, keeping the fields we don't
/// manage (buffer limits, event characters) as the driver reported them.
pub(crate) fn apply<P: AsRef<str>, D: Direction>(
    dcb: &mut DCB,
    config: &SerialConfig<P, D>,
    rts: RtsControl,
) {
    let flow = config.flow_control();

    dcb.BaudRate = config.baud_rate().as_u32();
    dcb.ByteSize = match config.data_bits() {
        DataBits::Five => 5,
        DataBits::Six => 6,
        DataBits::Seven => 7,
        DataBits::Eight => 8,
    };
    dcb.Parity = match config.parity() {
        Parity::None => NOPARITY,
        Parity::Odd => ODDPARITY,
        Parity::Even => EVENPARITY,
        Parity::Mark => MARKPARITY,
        Parity::Space => SPACEPARITY,
    };
    dcb.StopBits = match config.stop_bits() {
        StopBits::One => ONESTOPBIT,
        StopBits::OnePointFive => ONE5STOPBITS,
        StopBits::Two => TWOSTOPBITS,
    };

    let mut bits = dcb._bitfield;
    set_flag(&mut bits, F_BINARY, true);
    set_flag(&mut bits, F_PARITY, config.parity() != Parity::None);
    set_flag(&mut bits, F_OUTX_CTS_FLOW, flow == FlowControl::Hardware);
    set_flag(&mut bits, F_OUTX_DSR_FLOW, false);
    set_flag(&mut bits, F_DSR_SENSITIVITY, false);
    set_flag(&mut bits, F_OUT_X, flow == FlowControl::Software);
    set_flag(&mut bits, F_IN_X, flow == FlowControl::Software);
    set_flag(&mut bits, F_ERROR_CHAR, false);
    set_flag(&mut bits, F_NULL, false);
    // When set, any line error stalls all I/O until `ClearCommError` is called.
    set_flag(&mut bits, F_ABORT_ON_ERROR, false);
    let dtr = if config.dtr() {
        DTR_CONTROL_ENABLE
    } else {
        DTR_CONTROL_DISABLE
    };
    set_field(&mut bits, F_DTR_CONTROL_SHIFT, dtr);
    set_field(&mut bits, F_RTS_CONTROL_SHIFT, rts as u32);
    dcb._bitfield = bits;

    if flow == FlowControl::Software {
        dcb.XonChar = XON;
        dcb.XoffChar = XOFF;
    }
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
