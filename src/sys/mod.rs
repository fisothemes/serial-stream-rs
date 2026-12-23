//! OS primitives shared by the blocking and tokio streams.
//!
//! Each platform module exposes the same set of free functions. The stream
//! types own the handle and decide how data moves; this layer only opens and
//! configures the port.

use crate::{BaudRate, DataBits, FlowControl, Parity, StopBits};
use std::time::Duration;
use std::{error, fmt, io};

#[cfg(any(windows, test))]
mod device_id;

#[cfg(unix)]
mod errno;
#[cfg(unix)]
pub(crate) use errno::*;

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) use unix::*;

#[cfg(target_os = "macos")]
mod iokit;

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
mod unsupported;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
pub(crate) use unsupported::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

/// The line settings as the driver currently has them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LineSettings {
    pub(crate) baud_rate: BaudRate,
    pub(crate) data_bits: DataBits,
    pub(crate) parity: Parity,
    pub(crate) stop_bits: StopBits,
    pub(crate) flow_control: FlowControl,
}

/// One line setting to change on an open port.
#[cfg_attr(
    not(any(windows, target_os = "linux", target_os = "macos")),
    allow(dead_code)
)] // only where no backend exists
#[derive(Debug, Clone, Copy)]
pub(crate) enum Setting {
    BaudRate(BaudRate),
    DataBits(DataBits),
    Parity(Parity),
    StopBits(StopBits),
    FlowControl(FlowControl),
}

/// Sorts by name, then by the number at the end, so `ttyUSB2` comes before
/// `ttyUSB10`.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn sort_ports(ports: &mut [crate::PortInfo]) {
    fn natural_key(name: &str) -> (&str, u64) {
        let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit());
        (prefix, name[prefix.len()..].parse().unwrap_or(0))
    }
    ports.sort_by(|a, b| natural_key(&a.name).cmp(&natural_key(&b.name)));
}

/// Rejects what no port accepts, before the driver sees it, so every platform
/// fails the same way.
pub(crate) fn check_config<P: AsRef<str>, D: crate::config::Direction>(
    config: &crate::SerialConfig<P, D>,
) -> io::Result<()> {
    check_baud_rate(config.baud_rate())?;
    check_stop_bits(config.data_bits(), config.stop_bits())
}

/// The config's line settings, in the order they're applied.
#[cfg_attr(
    not(any(windows, target_os = "linux", target_os = "macos")),
    allow(dead_code)
)] // used by the backends
pub(crate) fn settings_of<P: AsRef<str>, D: crate::config::Direction>(
    config: &crate::SerialConfig<P, D>,
) -> [Setting; 5] {
    [
        Setting::BaudRate(config.baud_rate()),
        Setting::DataBits(config.data_bits()),
        Setting::Parity(config.parity()),
        Setting::StopBits(config.stop_bits()),
        Setting::FlowControl(config.flow_control()),
    ]
}

/// Checks that the driver kept every setting in the config. See
/// [`check_applied`].
#[cfg_attr(
    not(any(windows, target_os = "linux", target_os = "macos")),
    allow(dead_code)
)] // used by the backends
pub(crate) fn check_applied_config<P: AsRef<str>, D: crate::config::Direction>(
    config: &crate::SerialConfig<P, D>,
    actual: &LineSettings,
) -> io::Result<()> {
    settings_of(config)
        .into_iter()
        .try_for_each(|setting| check_applied(setting, actual))
}

/// Checks that the driver kept a setting. Some drivers silently ignore what
/// they can't do, such as mark parity or hardware flow control, and the port
/// would then send the wrong framing without any error.
///
/// The baud rate may differ by up to 2.5%, as serial2 allows: a driver can
/// report the nearest speed its clock divider makes.
pub(crate) fn check_applied(requested: Setting, actual: &LineSettings) -> io::Result<()> {
    let mismatch = match requested {
        Setting::BaudRate(want) => {
            let (want, got) = (want.as_u32(), actual.baud_rate.as_u32());
            (want.abs_diff(got) > want / 40).then(|| format!("baud rate {want} (it reports {got})"))
        }
        Setting::DataBits(want) => (want != actual.data_bits)
            .then(|| format!("{want} data bits (it reports {})", actual.data_bits)),
        Setting::Parity(want) => {
            (want != actual.parity).then(|| format!("parity {want} (it reports {})", actual.parity))
        }
        Setting::StopBits(want) => (want != actual.stop_bits)
            .then(|| format!("{want} stop bits (it reports {})", actual.stop_bits)),
        Setting::FlowControl(want) => (want != actual.flow_control)
            .then(|| format!("flow control {want} (it reports {})", actual.flow_control)),
    };
    match mismatch {
        Some(what) => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("the driver didn't apply {what}"),
        )),
        None => Ok(()),
    }
}

/// A baud rate of 0 means "hang up" to Linux, which drops DTR.
pub(crate) fn check_baud_rate(baud_rate: BaudRate) -> io::Result<()> {
    if baud_rate.as_u32() == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the baud rate can't be 0",
        ));
    }
    Ok(())
}

/// 1.5 stop bits only exists with 5 data bits, and 2 stop bits doesn't: a UART
/// sends 1.5 when asked for 2 with 5 data bits.
pub(crate) fn check_stop_bits(data_bits: DataBits, stop_bits: StopBits) -> io::Result<()> {
    let reason = match (data_bits, stop_bits) {
        (DataBits::Five, StopBits::Two) => "5 data bits can't have 2 stop bits; use 1.5",
        (DataBits::Five, _) | (_, StopBits::One | StopBits::Two) => return Ok(()),
        (_, StopBits::OnePointFive) => "1.5 stop bits needs 5 data bits",
    };
    Err(io::Error::new(io::ErrorKind::InvalidInput, reason))
}

/// Rejects a zero timeout, the same way `std::net::TcpStream` does.
pub(crate) fn check_timeout(timeout: Option<Duration>) -> io::Result<()> {
    if timeout == Some(Duration::ZERO) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cannot set a 0 duration timeout",
        ));
    }
    Ok(())
}

/// Puts the port's name in an error from opening it, so a typo in one of two
/// names says which. Keeps the error's kind, and the original error stays
/// reachable through `source()`, with its OS error code.
pub(crate) fn with_port(port: &str, err: io::Error) -> io::Error {
    if err.to_string().contains(port) {
        return err;
    }
    io::Error::new(
        err.kind(),
        PortError {
            port: port.to_owned(),
            source: err,
        },
    )
}

#[derive(Debug)]
struct PortError {
    port: String,
    source: io::Error,
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.port, self.source)
    }
}

impl error::Error for PortError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        Some(&self.source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(baud: u32) -> LineSettings {
        LineSettings {
            baud_rate: BaudRate::new(baud),
            data_bits: DataBits::Eight,
            parity: Parity::None,
            stop_bits: StopBits::One,
            flow_control: FlowControl::None,
        }
    }

    #[test]
    fn baud_rate_allows_two_and_a_half_percent() {
        let wanted = Setting::BaudRate(BaudRate::new(250_000));
        assert!(check_applied(wanted, &settings(250_000)).is_ok());
        assert!(check_applied(wanted, &settings(256_250)).is_ok());
        assert!(check_applied(wanted, &settings(243_750)).is_ok());
        let err = check_applied(wanted, &settings(230_400)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
        assert!(err.to_string().contains("230400"), "{err}");
    }

    #[test]
    fn ignored_setting_is_named() {
        let err = check_applied(Setting::Parity(Parity::Mark), &settings(9600)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
        assert_eq!(
            err.to_string(),
            "the driver didn't apply parity mark (it reports none)"
        );
    }

    #[test]
    fn open_errors_name_the_port() {
        let err = with_port("COM9", io::Error::from_raw_os_error(2));
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert!(err.to_string().starts_with("COM9: "), "{err}");
        let source = std::error::Error::source(&err)
            .and_then(|s| s.downcast_ref::<io::Error>())
            .expect("the original error");
        assert_eq!(source.raw_os_error(), Some(2));
    }

    #[test]
    fn a_name_already_in_the_message_isnt_repeated() {
        let err = io::Error::new(
            io::ErrorKind::PermissionDenied,
            "COM9 is open in another program",
        );
        assert_eq!(
            with_port("COM9", err).to_string(),
            "COM9 is open in another program"
        );
    }
}
