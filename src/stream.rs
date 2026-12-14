//! The parts of the stream types that are the same for blocking and tokio.
//!
//! Each macro expects `LineControls` and `InnerStream` from the calling module
//! in scope; `define_stream!` also expects `ReadHalf` and `WriteHalf`. Reading,
//! writing, flushing and timeouts differ between the two, so each module writes
//! those itself.

/// Defines `SerialStream<D>` with its line controls, `try_split`, the RS-485
/// mode switches and the handle traits. Doc comments passed in go on the
/// struct.
macro_rules! define_stream {
    ($(#[$doc:meta])*) => {
        $(#[$doc])*
        #[allow(private_bounds)]
        #[derive(Debug)]
        pub struct SerialStream<D: $crate::config::Direction = $crate::FullDuplex> {
            controls: LineControls<D>,
        }

        #[allow(private_bounds)]
        impl<D: $crate::config::Direction> SerialStream<D> {
            /// Settings, modem lines and breaks. Clone the result to use it from
            /// another thread or task while this stream reads or writes.
            pub fn line_controls(&self) -> &LineControls<D> {
                &self.controls
            }

            fn from_inner(inner: InnerStream) -> Self {
                Self {
                    controls: LineControls::new(inner),
                }
            }

            fn inner(&self) -> &InnerStream {
                self.controls.inner()
            }

            /// Moves the open port into another direction typestate.
            fn into_direction<E: $crate::config::Direction>(self) -> SerialStream<E> {
                SerialStream {
                    controls: self.controls.into_direction(),
                }
            }
        }

        $crate::handle::impl_as_handle!(SerialStream<D>);

        impl SerialStream<$crate::FullDuplex> {
            /// Splits the stream into a read half and a write half, which can
            /// move to different threads or tasks.
            pub fn try_split(self) -> std::io::Result<(ReadHalf, WriteHalf)> {
                Ok((
                    ReadHalf::new(self.controls.clone()),
                    WriteHalf::new(self.controls),
                ))
            }
        }

        impl SerialStream<$crate::HalfDuplex> {
            /// Hands RTS control to the driver (RS-485 transmit enable).
            ///
            /// Fails with `ResourceBusy` while copies of the line controls
            /// exist, and with `Unsupported` on a port without RS-485 mode. The
            /// error gives the stream back, still open in manual mode.
            pub fn try_into_auto(
                self,
            ) -> Result<SerialStream<$crate::AutoHalfDuplex>, $crate::ModeChangeError<Self>> {
                let switched = self
                    .controls
                    .check_unique()
                    .and_then(|()| self.inner().port().enable_auto_rts());
                match switched {
                    Ok(()) => Ok(self.into_direction()),
                    Err(error) => Err($crate::ModeChangeError::new(self, error)),
                }
            }
        }

        impl TryFrom<SerialStream<$crate::HalfDuplex>> for SerialStream<$crate::AutoHalfDuplex> {
            type Error = $crate::ModeChangeError<SerialStream<$crate::HalfDuplex>>;
            fn try_from(value: SerialStream<$crate::HalfDuplex>) -> Result<Self, Self::Error> {
                value.try_into_auto()
            }
        }

        impl SerialStream<$crate::AutoHalfDuplex> {
            /// Takes RTS control back from the driver. RTS starts low.
            ///
            /// Fails with `ResourceBusy` while copies of the line controls
            /// exist. The error gives the stream back, still open in RS-485
            /// mode.
            pub fn try_into_manual(
                self,
            ) -> Result<SerialStream<$crate::HalfDuplex>, $crate::ModeChangeError<Self>> {
                let switched = self
                    .controls
                    .check_unique()
                    .and_then(|()| self.inner().port().disable_auto_rts());
                match switched {
                    Ok(()) => Ok(self.into_direction()),
                    Err(error) => Err($crate::ModeChangeError::new(self, error)),
                }
            }
        }

        impl TryFrom<SerialStream<$crate::AutoHalfDuplex>> for SerialStream<$crate::HalfDuplex> {
            type Error = $crate::ModeChangeError<SerialStream<$crate::AutoHalfDuplex>>;
            fn try_from(value: SerialStream<$crate::AutoHalfDuplex>) -> Result<Self, Self::Error> {
                value.try_into_manual()
            }
        }
    };
}

/// Defines a split half named `$name`, with its line controls and the handle
/// traits. Doc comments passed in go on the struct.
macro_rules! define_half {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name {
            controls: LineControls,
        }

        impl $name {
            pub(super) fn new(controls: LineControls) -> Self {
                Self { controls }
            }

            /// Settings, modem lines and breaks, shared with the other half.
            pub fn line_controls(&self) -> &LineControls {
                &self.controls
            }

            fn inner(&self) -> &InnerStream {
                self.controls.inner()
            }
        }

        $crate::handle::impl_as_handle!($name);
    };
}

pub(crate) use {define_half, define_stream};
