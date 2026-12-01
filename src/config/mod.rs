mod baud_rate;
mod data_bits;
mod direction;
mod flow_control;
mod parity;
mod port;
mod stop_bits;

#[cfg_attr(not(windows), allow(unused_imports))]
pub(crate) use direction::{Direction, DirectionKind};
use std::time::Duration;

pub use baud_rate::BaudRate;
pub use data_bits::DataBits;
pub use direction::{AutoHalfDuplex, FullDuplex, HalfDuplex};
pub use flow_control::FlowControl;
pub use parity::Parity;
pub use port::Port;
pub use stop_bits::StopBits;

#[derive(Debug, Clone)]
#[allow(private_bounds)]
pub struct SerialConfig<P: AsRef<str>, D: Direction = FullDuplex> {
    port: Port<P>,
    baud_rate: BaudRate,
    data_bits: DataBits,
    parity: Parity,
    stop_bits: StopBits,
    flow_control: FlowControl,
    dtr: bool,
    rts: bool,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
    mode: D,
}

#[allow(private_bounds)]
impl<P: AsRef<str>, D: Direction> SerialConfig<P, D> {
    pub fn with_baud_rate(mut self, value: BaudRate) -> Self {
        self.baud_rate = value;
        self
    }

    pub fn with_data_bits(mut self, value: DataBits) -> Self {
        self.data_bits = value;
        self
    }

    pub fn with_parity(mut self, value: Parity) -> Self {
        self.parity = value;
        self
    }

    pub fn with_stop_bits(mut self, value: StopBits) -> Self {
        self.stop_bits = value;
        self
    }

    pub fn with_flow_control(mut self, value: FlowControl) -> Self {
        self.flow_control = value;
        self
    }

    pub fn with_dtr(mut self, value: bool) -> Self {
        self.dtr = value;
        self
    }

    pub fn with_rts(mut self, value: bool) -> Self {
        self.rts = value;
        self
    }

    pub fn with_read_timeout(mut self, timeout: impl Into<Option<Duration>>) -> Self {
        self.read_timeout = timeout.into();
        self
    }

    pub fn with_write_timeout(mut self, timeout: impl Into<Option<Duration>>) -> Self {
        self.write_timeout = timeout.into();
        self
    }

    pub fn port(&self) -> &Port<P> {
        &self.port
    }

    pub fn baud_rate(&self) -> BaudRate {
        self.baud_rate
    }

    pub fn data_bits(&self) -> DataBits {
        self.data_bits
    }

    pub fn parity(&self) -> Parity {
        self.parity
    }

    pub fn stop_bits(&self) -> StopBits {
        self.stop_bits
    }

    pub fn flow_control(&self) -> FlowControl {
        self.flow_control
    }

    pub fn dtr(&self) -> bool {
        self.dtr
    }

    pub fn rts(&self) -> bool {
        self.rts
    }

    pub fn read_timeout(&self) -> Option<Duration> {
        self.read_timeout
    }

    pub fn write_timeout(&self) -> Option<Duration> {
        self.write_timeout
    }

    pub fn mode(&self) -> &D {
        &self.mode
    }
}

impl<P: AsRef<str>> SerialConfig<P, FullDuplex> {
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
            read_timeout: None,
            write_timeout: None,
            mode: FullDuplex,
        }
    }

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
            read_timeout: self.read_timeout,
            write_timeout: self.write_timeout,
            mode: HalfDuplex,
        }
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

impl<P: AsRef<str>> From<SerialConfig<P, HalfDuplex>> for SerialConfig<P, FullDuplex> {
    fn from(config: SerialConfig<P, HalfDuplex>) -> Self {
        config.into_full_duplex()
    }
}

impl<P: AsRef<str>> From<SerialConfig<P, AutoHalfDuplex>> for SerialConfig<P, FullDuplex> {
    fn from(config: SerialConfig<P, AutoHalfDuplex>) -> Self {
        config.into_full_duplex()
    }
}

impl<P: AsRef<str>> SerialConfig<P, HalfDuplex> {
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
            read_timeout: self.read_timeout,
            write_timeout: self.write_timeout,
            mode: FullDuplex,
        }
    }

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
            read_timeout: self.read_timeout,
            write_timeout: self.write_timeout,
            mode: AutoHalfDuplex::default(),
        }
    }
}

impl<P: AsRef<str>> From<SerialConfig<P, AutoHalfDuplex>> for SerialConfig<P, HalfDuplex> {
    fn from(config: SerialConfig<P, AutoHalfDuplex>) -> Self {
        config.into_manual()
    }
}

impl<P: AsRef<str>> SerialConfig<P, AutoHalfDuplex> {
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
            read_timeout: self.read_timeout,
            write_timeout: self.write_timeout,
            mode: FullDuplex,
        }
    }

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
            read_timeout: self.read_timeout,
            write_timeout: self.write_timeout,
            mode: HalfDuplex,
        }
    }

    pub fn with_delay_before_send(mut self, delay: Duration) -> Self {
        self.mode = self.mode.with_delay_before_send(delay);
        self
    }

    pub fn with_delay_after_send(mut self, delay: Duration) -> Self {
        self.mode = self.mode.with_delay_after_send(delay);
        self
    }

    pub fn with_inverted_rts(mut self, invert: bool) -> Self {
        self.mode = self.mode.with_invert_rts(invert);
        self
    }
}

impl<P: AsRef<str>> From<SerialConfig<P, HalfDuplex>> for SerialConfig<P, AutoHalfDuplex> {
    fn from(config: SerialConfig<P, HalfDuplex>) -> Self {
        config.into_auto()
    }
}
