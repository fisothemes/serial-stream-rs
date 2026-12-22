//! Line control types shared by the blocking and tokio streams.

/// The input lines of a port at one moment.
///
/// On a null-modem cable, the other end's DTR usually shows here as DSR and
/// CD, and its RTS as CTS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct ModemStatus {
    /// Clear To Send.
    pub cts: bool,
    /// Data Set Ready.
    pub dsr: bool,
    /// Ring Indicator.
    pub ri: bool,
    /// Carrier Detect (also called DCD or RLSD).
    pub cd: bool,
}

/// What a line-change wait found.
///
/// `modem_status` is read after the wait ends, so it's the current state, not
/// a report of what changed. A wait can end without any visible change: the
/// OS reports some events late or more than once. Compare with the last
/// status you saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct LineChange {
    /// The input lines when the wait ended.
    pub modem_status: ModemStatus,
    /// Whether a break arrived since the previous wait. Always `false` on
    /// macOS, which doesn't report breaks.
    pub break_received: bool,
}

/// Defines `LineControls` in the calling module, around that module's
/// `InnerStream`. Each module adds its own `wait_line_change`.
macro_rules! define_line_controls {
    () => {
        /// Settings, modem lines and breaks for an open port.
        ///
        /// Get one with `line_controls()` on a stream or a split half. Borrow
        /// it for a quick call, or clone it to use from another thread or task:
        /// every copy controls the same port, and the port stays open until the
        /// last stream, half or `LineControls` is dropped.
        ///
        /// The getters read from the driver, so they show the port's real state.
        ///
        /// `set_rts` only exists in modes where RTS is yours: full duplex and
        /// manual half duplex. In [`AutoHalfDuplex`](crate::AutoHalfDuplex) mode
        /// the driver owns it.
        #[allow(private_bounds)]
        #[derive(Debug, Clone)]
        pub struct LineControls<D: crate::config::Direction = crate::FullDuplex> {
            inner: InnerStream,
            direction: std::marker::PhantomData<D>,
        }

        #[allow(private_bounds)]
        impl<D: crate::config::Direction> LineControls<D> {
            pub(crate) fn new(inner: InnerStream) -> Self {
                Self { inner, direction: std::marker::PhantomData }
            }

            pub(crate) fn inner(&self) -> &InnerStream {
                &self.inner
            }

            pub(crate) fn into_direction<E: crate::config::Direction>(self) -> LineControls<E> {
                LineControls::new(self.inner)
            }

            /// Refuses a mode change while copies of these controls exist, so an
            /// old copy can't keep driving RTS in the wrong mode.
            pub(crate) fn check_unique(&self) -> std::io::Result<()> {
                if self.inner.is_unique() {
                    Ok(())
                } else {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::ResourceBusy,
                        "drop cloned LineControls before changing the port's mode",
                    ))
                }
            }

            fn settings(&self) -> std::io::Result<crate::sys::LineSettings> {
                self.inner.port().line_settings()
            }

            /// Applies a setting, then reads it back: a driver that silently
            /// ignores it fails with `Unsupported`.
            fn set(&self, setting: crate::sys::Setting) -> std::io::Result<()> {
                self.inner.port().set_line_setting(setting)?;
                crate::sys::check_applied(setting, &self.settings()?)
            }

            /// The current line speed.
            pub fn baud_rate(&self) -> std::io::Result<crate::BaudRate> {
                Ok(self.settings()?.baud_rate)
            }

            /// Changes the line speed without closing the port. 0 is rejected with
            /// [`ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput).
            ///
            /// The change applies at once, including to bytes still waiting to
            /// be sent, which go out at the new speed. To finish them at the old
            /// speed, call `flush_hardware` first; on a USB adapter, also wait a
            /// few character times, as the adapter may still hold some.
            pub fn set_baud_rate(&self, baud_rate: crate::BaudRate) -> std::io::Result<()> {
                crate::sys::check_baud_rate(baud_rate)?;
                self.set(crate::sys::Setting::BaudRate(baud_rate))
            }

            /// The current number of data bits.
            pub fn data_bits(&self) -> std::io::Result<crate::DataBits> {
                Ok(self.settings()?.data_bits)
            }

            /// Changes the number of data bits. Fails with
            /// [`ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput) if
            /// the current stop bits don't go with it (see
            /// [`StopBits`](crate::StopBits)).
            pub fn set_data_bits(&self, data_bits: crate::DataBits) -> std::io::Result<()> {
                crate::sys::check_stop_bits(data_bits, self.stop_bits()?)?;
                self.set(crate::sys::Setting::DataBits(data_bits))
            }

            /// The current parity setting.
            pub fn parity(&self) -> std::io::Result<crate::Parity> {
                Ok(self.settings()?.parity)
            }

            /// Changes the parity setting.
            pub fn set_parity(&self, parity: crate::Parity) -> std::io::Result<()> {
                self.set(crate::sys::Setting::Parity(parity))
            }

            /// The current number of stop bits.
            pub fn stop_bits(&self) -> std::io::Result<crate::StopBits> {
                Ok(self.settings()?.stop_bits)
            }

            /// Changes the number of stop bits. Fails with
            /// [`ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput) if
            /// they don't go with the current data bits (see
            /// [`StopBits`](crate::StopBits)).
            pub fn set_stop_bits(&self, stop_bits: crate::StopBits) -> std::io::Result<()> {
                crate::sys::check_stop_bits(self.data_bits()?, stop_bits)?;
                self.set(crate::sys::Setting::StopBits(stop_bits))
            }

            /// The current flow control setting.
            pub fn flow_control(&self) -> std::io::Result<crate::FlowControl> {
                Ok(self.settings()?.flow_control)
            }

            /// Changes the flow control setting.
            ///
            /// [`FlowControl::Hardware`](crate::FlowControl::Hardware) hands RTS
            /// to the driver, so it's only allowed in full-duplex mode. Turning
            /// it off returns RTS to the level you last set.
            pub fn set_flow_control(&self, flow_control: crate::FlowControl) -> std::io::Result<()> {
                if flow_control == crate::FlowControl::Hardware && !D::ALLOWS_HARDWARE_FLOW {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "hardware flow control uses RTS, so it can't be combined with half-duplex mode",
                    ));
                }
                self.set(crate::sys::Setting::FlowControl(flow_control))
            }

            /// Sets the DTR line.
            pub fn set_dtr(&self, level: bool) -> std::io::Result<()> {
                self.inner.port().set_dtr(level)
            }

            /// Starts (`true`) or ends (`false`) a break: the transmit line is
            /// held low until you end it. DMX512 and LIN use breaks to mark the
            /// start of a frame.
            pub fn set_break(&self, on: bool) -> std::io::Result<()> {
                self.inner.port().set_break(on)
            }

            /// The input lines right now.
            pub fn modem_status(&self) -> std::io::Result<crate::ModemStatus> {
                self.inner.port().modem_status()
            }
        }

        impl LineControls<crate::FullDuplex> {
            /// Sets the RTS line.
            ///
            /// Fails with [`ErrorKind::InvalidInput`](std::io::ErrorKind::InvalidInput)
            /// while hardware flow control owns RTS.
            pub fn set_rts(&self, level: bool) -> std::io::Result<()> {
                self.inner.port().set_rts(level)
            }
        }

        impl LineControls<crate::HalfDuplex> {
            /// Sets the RTS line, for example to switch an RS-485 transceiver
            /// between sending and receiving. Call `flush_hardware` on the stream
            /// first if RTS must not change until your data has been sent.
            pub fn set_rts(&self, level: bool) -> std::io::Result<()> {
                self.inner.port().set_rts(level)
            }
        }

        crate::handle::impl_as_handle!(LineControls<D>);
    };
}

pub(crate) use define_line_controls;
