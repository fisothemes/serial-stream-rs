use std::fmt;
use std::io;
use std::str::FromStr;

/// Line speed in bits per second.
///
/// The constants cover the common rates. Use [`BaudRate::new`] or `From<u32>`
/// for any other rate; whether the adapter accepts it is up to the driver.
/// 0 is never accepted: opening a port or changing its speed to 0 fails with
/// [`ErrorKind::InvalidInput`](io::ErrorKind::InvalidInput).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct BaudRate(u32);

#[allow(missing_docs)] // Each constant is its own number.
impl BaudRate {
    pub const B110: BaudRate = BaudRate(110);
    pub const B300: BaudRate = BaudRate(300);
    pub const B600: BaudRate = BaudRate(600);
    pub const B1200: BaudRate = BaudRate(1200);
    pub const B2400: BaudRate = BaudRate(2400);
    pub const B4800: BaudRate = BaudRate(4800);
    pub const B9600: BaudRate = BaudRate(9600);
    pub const B19200: BaudRate = BaudRate(19200);
    /// The MIDI rate.
    pub const B31250: BaudRate = BaudRate(31250);
    pub const B38400: BaudRate = BaudRate(38400);
    pub const B57600: BaudRate = BaudRate(57600);
    pub const B115200: BaudRate = BaudRate(115200);
    pub const B230400: BaudRate = BaudRate(230400);
    pub const B250000: BaudRate = BaudRate(250000);
    pub const B460800: BaudRate = BaudRate(460800);
    pub const B921600: BaudRate = BaudRate(921600);
}

impl BaudRate {
    /// A custom rate.
    pub fn new(baud_rate: u32) -> Self {
        Self(baud_rate)
    }

    /// The rate in bits per second.
    pub fn as_u32(self) -> u32 {
        self.0
    }
}

impl From<u32> for BaudRate {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<BaudRate> for u32 {
    fn from(value: BaudRate) -> Self {
        value.0
    }
}

/// 9600, as in pyserial.
impl Default for BaudRate {
    fn default() -> Self {
        Self::B9600
    }
}

/// The rate as a number, such as `9600`.
impl fmt::Display for BaudRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Parses a positive number, such as `"9600"`.
impl FromStr for BaudRate {
    type Err = io::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().parse::<u32>() {
            Ok(rate) if rate > 0 => Ok(Self(rate)),
            _ => Err(super::parse_error("baud rate", s, "a positive number")),
        }
    }
}
