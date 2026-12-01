use std::fmt;
use std::io;
use std::str::FromStr;

/// Number of data bits in each character. The default is eight.
///
/// Converts to and from `u8` (5 to 8); serde stores it as that number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(into = "u8", try_from = "u8"))]
pub enum DataBits {
    /// 8 data bits.
    #[default]
    Eight,
    /// 7 data bits.
    Seven,
    /// 6 data bits.
    Six,
    /// 5 data bits.
    Five,
}

impl From<DataBits> for u8 {
    fn from(value: DataBits) -> Self {
        match value {
            DataBits::Five => 5,
            DataBits::Six => 6,
            DataBits::Seven => 7,
            DataBits::Eight => 8,
        }
    }
}

impl TryFrom<u8> for DataBits {
    type Error = io::Error;

    /// Fails with [`ErrorKind::InvalidInput`](io::ErrorKind::InvalidInput)
    /// outside 5 to 8.
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            5 => Ok(Self::Five),
            6 => Ok(Self::Six),
            7 => Ok(Self::Seven),
            8 => Ok(Self::Eight),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{value} data bits is not supported; use 5 to 8"),
            )),
        }
    }
}

/// The number of bits, such as `8`.
impl fmt::Display for DataBits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        u8::from(*self).fmt(f)
    }
}

/// Parses `"5"` to `"8"`.
impl FromStr for DataBits {
    type Err = io::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.trim()
            .parse::<u8>()
            .ok()
            .and_then(|bits| Self::try_from(bits).ok())
            .ok_or_else(|| super::parse_error("data bits", s, "5, 6, 7 or 8"))
    }
}
