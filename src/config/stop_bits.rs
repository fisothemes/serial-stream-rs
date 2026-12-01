use std::fmt;
use std::io;
use std::str::FromStr;

/// Number of stop bits after each character. The default is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum StopBits {
    /// 1 stop bit.
    #[default]
    One,
    /// 1.5 stop bits. Usually only valid with 5 data bits.
    OnePointFive,
    /// 2 stop bits.
    Two,
}

/// The lowercase name, such as `"1.5"`. Parses back with `FromStr`.
impl fmt::Display for StopBits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::One => "1",
            Self::OnePointFive => "1.5",
            Self::Two => "2",
        })
    }
}

/// Parses the `Display` form or a common short form, ignoring case.
impl FromStr for StopBits {
    type Err = io::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "1" | "one" => Ok(Self::One),
            "1.5" | "one_point_five" => Ok(Self::OnePointFive),
            "2" | "two" => Ok(Self::Two),
            _ => Err(super::parse_error("stop bits", s, "1, 1.5 or 2")),
        }
    }
}
