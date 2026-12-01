use std::fmt;
use std::io;
use std::str::FromStr;

/// Parity bit added to each character. The default is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Parity {
    /// No parity bit.
    #[default]
    None,
    /// The parity bit makes the number of 1 bits even.
    Even,
    /// The parity bit makes the number of 1 bits odd.
    Odd,
    /// The parity bit is always 1.
    Mark,
    /// The parity bit is always 0.
    Space,
}

/// The lowercase name, such as `"even"`. Parses back with `FromStr`.
impl fmt::Display for Parity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "none",
            Self::Even => "even",
            Self::Odd => "odd",
            Self::Mark => "mark",
            Self::Space => "space",
        })
    }
}

/// Parses the `Display` form or a common short form, ignoring case.
impl FromStr for Parity {
    type Err = io::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "n" => Ok(Self::None),
            "even" | "e" => Ok(Self::Even),
            "odd" | "o" => Ok(Self::Odd),
            "mark" | "m" => Ok(Self::Mark),
            "space" | "s" => Ok(Self::Space),
            _ => Err(super::parse_error(
                "parity",
                s,
                "none, even, odd, mark or space",
            )),
        }
    }
}
