/// How the two ends pause each other when a buffer fills up. The default is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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
