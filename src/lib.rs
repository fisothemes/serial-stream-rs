#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(missing_docs)]

pub mod blocking;
#[cfg(feature = "tokio")]
#[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
pub mod tokio;

mod handle;
pub(crate) mod sys;

mod config;
mod line_controls;
mod mode_error;
mod port_info;
mod purge;
mod stream;

pub use config::*;
pub use line_controls::{LineChange, ModemStatus};
pub use mode_error::ModeChangeError;
pub use port_info::*;
pub use purge::*;

/// Lists the serial ports the OS currently knows about, with whatever hardware
/// details it reports. Sorted so `COM2` comes before `COM10`.
///
/// ```no_run
/// for port in serial_stream::available_ports()? {
///     match port.usb() {
///         Some(usb) => println!("{} is USB {:04X}:{:04X}", port.name, usb.vid, usb.pid),
///         None => println!("{}", port.name),
///     }
/// }
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn available_ports() -> Result<Vec<PortInfo>> {
    sys::available_ports()
}
pub use std::io::{Error, ErrorKind, Result};
