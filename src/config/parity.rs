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
