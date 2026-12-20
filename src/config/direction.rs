use std::time::Duration;

/// Sealed marker trait for the stream direction typestates.
pub(crate) trait Direction {
    /// Whether the driver may own RTS through hardware flow control. Only
    /// full-duplex streams allow it: in the half-duplex modes RTS belongs to
    /// you or to the RS-485 toggle.
    const ALLOWS_HARDWARE_FLOW: bool;

    // Only systems with a backend read it.
    #[cfg_attr(
        not(any(windows, target_os = "linux", target_os = "macos")),
        allow(dead_code)
    )]
    /// Lets the OS layer see which mode, and which RS-485 settings, it must apply.
    fn kind(&self) -> DirectionKind<'_>;
}

#[cfg_attr(
    not(any(windows, target_os = "linux", target_os = "macos")),
    allow(dead_code)
)]
#[derive(Debug, Clone, Copy)]
pub(crate) enum DirectionKind<'a> {
    Full,
    Half,
    AutoHalf(&'a AutoHalfDuplex),
}

/// Full-duplex mode, the default. Both directions work at once, so the stream
/// can be split into a reader and a writer.
#[derive(Debug, Clone, Copy, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FullDuplex;

impl Direction for FullDuplex {
    const ALLOWS_HARDWARE_FLOW: bool = true;

    fn kind(&self) -> DirectionKind<'_> {
        DirectionKind::Full
    }
}

/// Manual half-duplex mode. You drive RTS yourself through the stream's line
/// controls, for example to switch an RS-485 transceiver between sending and
/// receiving.
/// The stream can't be split, so only one side of your code uses the bus.
#[derive(Debug, Clone, Copy, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HalfDuplex;

impl Direction for HalfDuplex {
    const ALLOWS_HARDWARE_FLOW: bool = false;

    fn kind(&self) -> DirectionKind<'_> {
        DirectionKind::Half
    }
}

/// Automatic half-duplex mode (RS-485). The driver raises RTS while it sends
/// and lowers it afterwards.
///
/// The settings below map to the Linux RS-485 options. Windows only supports
/// the defaults (no delays, RTS not inverted, no bus termination); any other
/// value makes `open` and `try_into_auto` return
/// [`ErrorKind::Unsupported`](std::io::ErrorKind::Unsupported). macOS has no
/// RS-485 mode, so they return it there whatever the settings.
#[derive(Debug, Clone, Copy, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct AutoHalfDuplex {
    #[cfg_attr(
        feature = "serde",
        serde(rename = "delay_before_send_ms", with = "super::serde_millis")
    )]
    delay_before_send: Duration,
    #[cfg_attr(
        feature = "serde",
        serde(rename = "delay_after_send_ms", with = "super::serde_millis")
    )]
    delay_after_send: Duration,
    invert_rts: bool,
    terminate_bus: bool,
}

impl AutoHalfDuplex {
    /// Sets every option at once. [`Default`] gives no delays, normal RTS and
    /// no bus termination.
    pub fn new(
        delay_before_send: Duration,
        delay_after_send: Duration,
        invert_rts: bool,
        terminate_bus: bool,
    ) -> Self {
        Self {
            delay_before_send,
            delay_after_send,
            invert_rts,
            terminate_bus,
        }
    }

    /// Time between raising RTS and sending the first bit.
    #[must_use]
    pub fn with_delay_before_send(mut self, value: Duration) -> Self {
        self.delay_before_send = value;
        self
    }

    /// Time between the last bit and lowering RTS.
    #[must_use]
    pub fn with_delay_after_send(mut self, value: Duration) -> Self {
        self.delay_after_send = value;
        self
    }

    /// Drives RTS low while sending instead of high.
    #[must_use]
    pub fn with_invert_rts(mut self, value: bool) -> Self {
        self.invert_rts = value;
        self
    }

    /// Switches on the adapter's bus termination resistor, if it has one.
    #[must_use]
    pub fn with_terminate_bus(mut self, value: bool) -> Self {
        self.terminate_bus = value;
        self
    }

    /// Time between raising RTS and sending the first bit.
    pub fn delay_before_send(&self) -> Duration {
        self.delay_before_send
    }

    /// Time between the last bit and lowering RTS.
    pub fn delay_after_send(&self) -> Duration {
        self.delay_after_send
    }

    /// Whether RTS is driven low while sending.
    pub fn invert_rts(&self) -> bool {
        self.invert_rts
    }

    /// Whether bus termination is switched on.
    pub fn terminate_bus(&self) -> bool {
        self.terminate_bus
    }
}

impl Direction for AutoHalfDuplex {
    const ALLOWS_HARDWARE_FLOW: bool = false;

    fn kind(&self) -> DirectionKind<'_> {
        DirectionKind::AutoHalf(self)
    }
}
