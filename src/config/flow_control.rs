use std::fmt;
use std::io;
use std::str::FromStr;

/// How the two ends pause each other when a buffer fills up. The default is none.
///
/// Marked `#[non_exhaustive]` so more modes (such as DTR/DSR) can be added
/// without a breaking change; `match` on it needs a `_` arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum FlowControl {
    /// No flow control.
    #[default]
    None,
    /// RTS/CTS handshaking. RTS is then driven by the driver, so this can't be
    /// combined with the half-duplex modes.
    Hardware,
    /// XON/XOFF characters in the data stream.
    Software,
}

/// The lowercase name, such as `"hardware"`. Parses back with `FromStr`.
impl fmt::Display for FlowControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "none",
            Self::Hardware => "hardware",
            Self::Software => "software",
        })
    }
}

/// Parses the `Display` form or a common short form, ignoring case.
impl FromStr for FlowControl {
    type Err = io::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" => Ok(Self::None),
            "hardware" | "rtscts" | "rts/cts" => Ok(Self::Hardware),
            "software" | "xonxoff" | "xon/xoff" => Ok(Self::Software),
            _ => Err(super::parse_error(
                "flow control",
                s,
                "none, hardware or software",
            )),
        }
    }
}
