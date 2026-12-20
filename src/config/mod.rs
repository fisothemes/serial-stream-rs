mod baud_rate;
mod data_bits;
mod direction;
mod flow_control;
mod parity;
mod port;
#[cfg(feature = "serde")]
mod serde_millis;
mod stop_bits;

// Only systems with a backend read the direction kind.
#[cfg_attr(
    not(any(windows, target_os = "linux", target_os = "macos")),
    allow(unused_imports)
)]
pub(crate) use direction::{Direction, DirectionKind};
use std::io;
use std::time::Duration;

/// The error every `FromStr` impl in this crate returns.
fn parse_error(setting: &str, value: &str, expected: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("invalid {setting} {value:?}; expected {expected}"),
    )
}

pub use baud_rate::BaudRate;
pub use data_bits::DataBits;
pub use direction::{AutoHalfDuplex, FullDuplex, HalfDuplex};
pub use flow_control::FlowControl;
pub use parity::Parity;
pub use port::Port;
pub use stop_bits::StopBits;

/// Settings for opening a serial port.
///
/// The defaults match pyserial: 9600 baud, 8 data bits, no parity, 1 stop
/// bit, no flow control, and DTR and RTS high.
///
/// Many Arduino-style boards restart when DTR goes high, so opening the port
/// with the defaults restarts them. Use [`with_dtr(false)`](Self::with_dtr) to
/// leave the board running.
///
/// The config holds only the line settings both ends must agree on. Timeouts
/// belong to the stream, as with `TcpStream`: blocking streams have
/// `set_read_timeout`, and async streams use `tokio::time::timeout`.
///
/// `D` picks the direction mode the port opens in: [`FullDuplex`] (the
/// default), [`HalfDuplex`] or [`AutoHalfDuplex`]. The `into_*` methods move
/// between them. There are deliberately no `From` conversions between modes:
/// they would leave `SerialStream::open` unable to tell which mode you meant.
///
/// ```
/// use serial_stream::{BaudRate, Parity, SerialConfig};
///
/// let config = SerialConfig::new("COM3")
///     .with_baud_rate(BaudRate::B115200)
///     .with_parity(Parity::Even);
///
/// assert_eq!(config.baud_rate(), BaudRate::B115200);
/// ```
///
/// A port name on its own, or a `(name, BaudRate)` pair, converts into a
/// config, so `SerialStream::open("COM3")` works directly.
///
/// With the `serde` feature, a config saves and loads with only `port`
/// required. The RS-485 settings sit alongside the others, with delays stored
/// as whole milliseconds:
///
/// ```toml
/// port = "COM3"
/// baud_rate = 115200
/// data_bits = 8
/// parity = "even"
/// ```
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[allow(private_bounds)]
pub struct SerialConfig<P: AsRef<str>, D: Direction = FullDuplex> {
    port: Port<P>,
    #[cfg_attr(feature = "serde", serde(default))]
    baud_rate: BaudRate,
    #[cfg_attr(feature = "serde", serde(default))]
    data_bits: DataBits,
    #[cfg_attr(feature = "serde", serde(default))]
    parity: Parity,
    #[cfg_attr(feature = "serde", serde(default))]
    stop_bits: StopBits,
    #[cfg_attr(feature = "serde", serde(default))]
    flow_control: FlowControl,
    #[cfg_attr(feature = "serde", serde(default = "high"))]
    dtr: bool,
    #[cfg_attr(feature = "serde", serde(default = "high"))]
    rts: bool,
    #[cfg_attr(feature = "serde", serde(flatten))]
    mode: D,
}

/// DTR and RTS start high unless the config says otherwise, as in pyserial.
#[cfg(feature = "serde")]
fn high() -> bool {
    true
}

#[allow(private_bounds)]
impl<P: AsRef<str>, D: Direction> SerialConfig<P, D> {
    /// Sets the line speed. `open` rejects 0 with
    /// [`ErrorKind::InvalidInput`](io::ErrorKind::InvalidInput).
    #[must_use]
    pub fn with_baud_rate(mut self, value: BaudRate) -> Self {
        self.baud_rate = value;
        self
    }

    /// Sets the number of data bits per character.
    #[must_use]
    pub fn with_data_bits(mut self, value: DataBits) -> Self {
        self.data_bits = value;
        self
    }

    /// Sets the parity bit.
    #[must_use]
    pub fn with_parity(mut self, value: Parity) -> Self {
        self.parity = value;
        self
    }

    /// Sets the number of stop bits. See [`StopBits`] for which go with which
    /// data bits; `open` checks the pair.
    #[must_use]
    pub fn with_stop_bits(mut self, value: StopBits) -> Self {
        self.stop_bits = value;
        self
    }

    /// Sets the flow control. [`FlowControl::Hardware`] can't be combined with
    /// half-duplex modes: `open` returns
    /// [`ErrorKind::InvalidInput`](io::ErrorKind::InvalidInput) for that pair.
    #[must_use]
    pub fn with_flow_control(mut self, value: FlowControl) -> Self {
        self.flow_control = value;
        self
    }

    /// Sets the DTR line level after opening. High by default.
    ///
    /// `false` stops opening the port from restarting boards that reset on DTR,
    /// such as most Arduinos. Some drivers still raise DTR for a moment while
    /// the port opens, so a few boards restart anyway.
    #[must_use]
    pub fn with_dtr(mut self, value: bool) -> Self {
        self.dtr = value;
        self
    }

    /// Sets the RTS line level after opening. High by default. Ignored with
    /// hardware flow control and in [`AutoHalfDuplex`] mode, where the driver drives RTS.
    #[must_use]
    pub fn with_rts(mut self, value: bool) -> Self {
        self.rts = value;
        self
    }

    /// The port name.
    pub fn port(&self) -> &Port<P> {
        &self.port
    }

    /// The line speed.
    pub fn baud_rate(&self) -> BaudRate {
        self.baud_rate
    }

    /// The number of data bits.
    pub fn data_bits(&self) -> DataBits {
        self.data_bits
    }

    /// The parity setting.
    pub fn parity(&self) -> Parity {
        self.parity
    }

    /// The number of stop bits.
    pub fn stop_bits(&self) -> StopBits {
        self.stop_bits
    }

    /// The flow control setting.
    pub fn flow_control(&self) -> FlowControl {
        self.flow_control
    }

    /// The DTR level set on open.
    pub fn dtr(&self) -> bool {
        self.dtr
    }

    /// The RTS level set on open.
    pub fn rts(&self) -> bool {
        self.rts
    }

    /// The direction mode and, for [`AutoHalfDuplex`], its RS-485 settings.
    pub fn mode(&self) -> &D {
        &self.mode
    }
}

impl<P: AsRef<str>> SerialConfig<P, FullDuplex> {
    /// A full-duplex config for `port` with default settings.
    pub fn new(port: P) -> Self {
        Self {
            port: port.into(),
            baud_rate: BaudRate::default(),
            data_bits: DataBits::default(),
            parity: Parity::default(),
            stop_bits: StopBits::default(),
            flow_control: FlowControl::default(),
            dtr: true,
            rts: true,
            mode: FullDuplex,
        }
    }

    /// Switches to manual half-duplex mode, keeping every other setting.
    #[must_use]
    pub fn into_half_duplex(self) -> SerialConfig<P, HalfDuplex> {
        SerialConfig {
            port: self.port,
            baud_rate: self.baud_rate,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
            flow_control: self.flow_control,
            dtr: self.dtr,
            rts: self.rts,
            mode: HalfDuplex,
        }
    }

    /// Switches to automatic half-duplex (RS-485) mode with default RS-485
    /// settings, keeping every other setting.
    #[must_use]
    pub fn into_auto(self) -> SerialConfig<P, AutoHalfDuplex> {
        self.into_half_duplex().into_auto()
    }
}

impl<P: AsRef<str>> From<P> for SerialConfig<P, FullDuplex> {
    fn from(port: P) -> Self {
        Self::new(port)
    }
}

impl<P: AsRef<str>> From<(P, BaudRate)> for SerialConfig<P, FullDuplex> {
    fn from((port, baud_rate): (P, BaudRate)) -> Self {
        Self::new(port).with_baud_rate(baud_rate)
    }
}

impl<P: AsRef<str>> SerialConfig<P, HalfDuplex> {
    /// Switches back to full-duplex mode, keeping every other setting.
    #[must_use]
    pub fn into_full_duplex(self) -> SerialConfig<P, FullDuplex> {
        SerialConfig {
            port: self.port,
            baud_rate: self.baud_rate,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
            flow_control: self.flow_control,
            dtr: self.dtr,
            rts: self.rts,
            mode: FullDuplex,
        }
    }

    /// Switches to automatic half-duplex (RS-485) mode with default RS-485 settings.
    #[must_use]
    pub fn into_auto(self) -> SerialConfig<P, AutoHalfDuplex> {
        SerialConfig {
            port: self.port,
            baud_rate: self.baud_rate,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
            flow_control: self.flow_control,
            dtr: self.dtr,
            rts: self.rts,
            mode: AutoHalfDuplex::default(),
        }
    }
}

impl<P: AsRef<str>> SerialConfig<P, AutoHalfDuplex> {
    /// Switches back to full-duplex mode, keeping every other setting.
    #[must_use]
    pub fn into_full_duplex(self) -> SerialConfig<P, FullDuplex> {
        SerialConfig {
            port: self.port,
            baud_rate: self.baud_rate,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
            flow_control: self.flow_control,
            dtr: self.dtr,
            rts: self.rts,
            mode: FullDuplex,
        }
    }

    /// Switches to manual half-duplex mode, dropping the RS-485 settings.
    #[must_use]
    pub fn into_manual(self) -> SerialConfig<P, HalfDuplex> {
        SerialConfig {
            port: self.port,
            baud_rate: self.baud_rate,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
            flow_control: self.flow_control,
            dtr: self.dtr,
            rts: self.rts,
            mode: HalfDuplex,
        }
    }

    /// Sets the time between raising RTS and sending. See [`AutoHalfDuplex`].
    #[must_use]
    pub fn with_delay_before_send(mut self, delay: Duration) -> Self {
        self.mode = self.mode.with_delay_before_send(delay);
        self
    }

    /// Sets the time between the last bit and lowering RTS. See [`AutoHalfDuplex`].
    #[must_use]
    pub fn with_delay_after_send(mut self, delay: Duration) -> Self {
        self.mode = self.mode.with_delay_after_send(delay);
        self
    }

    /// Drives RTS low while sending instead of high. See [`AutoHalfDuplex`].
    #[must_use]
    pub fn with_invert_rts(mut self, invert: bool) -> Self {
        self.mode = self.mode.with_invert_rts(invert);
        self
    }

    /// Switches on the adapter's bus termination, if it has one. See [`AutoHalfDuplex`].
    #[must_use]
    pub fn with_terminate_bus(mut self, terminate: bool) -> Self {
        self.mode = self.mode.with_terminate_bus(terminate);
        self
    }
}
