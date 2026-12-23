//! Settings the crate rejects itself, before any driver sees them. None of
//! these need a port: the check runs before the port is opened.

use serial_stream::blocking::SerialStream;
use serial_stream::{BaudRate, DataBits, ErrorKind, Port, SerialConfig, StopBits};

/// A name no system has, so a test fails loudly if validation is skipped.
const NO_PORT: &str = "serial-stream-test-no-such-port";

#[test]
fn zero_baud_rate_is_rejected() {
    let err = SerialStream::open((NO_PORT, BaudRate::new(0))).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput, "{err}");
}

#[test]
fn one_and_a_half_stop_bits_need_five_data_bits() {
    let config = SerialConfig::new(NO_PORT).with_stop_bits(StopBits::OnePointFive);
    let err = SerialStream::open(config).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput, "{err}");
}

#[test]
fn five_data_bits_cant_have_two_stop_bits() {
    let config = SerialConfig::new(NO_PORT)
        .with_data_bits(DataBits::Five)
        .with_stop_bits(StopBits::Two);
    let err = SerialStream::open(config).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput, "{err}");
}

#[test]
fn valid_pairs_reach_the_open() {
    // A valid config gets past validation, so the error comes from opening a
    // port that doesn't exist.
    let config = SerialConfig::new(NO_PORT)
        .with_data_bits(DataBits::Five)
        .with_stop_bits(StopBits::OnePointFive);
    let err = SerialStream::open(config).unwrap_err();
    assert_ne!(err.kind(), ErrorKind::InvalidInput, "{err}");
}

#[test]
fn a_missing_port_is_named_in_the_error() {
    let err = SerialStream::open(NO_PORT).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound, "{err}");
    assert!(err.to_string().contains(NO_PORT), "{err}");
}

#[test]
fn data_bits_sort_by_count() {
    assert!(DataBits::Five < DataBits::Six);
    assert!(DataBits::Seven < DataBits::Eight);
    assert_eq!(DataBits::default(), DataBits::Eight);
}

#[test]
fn borrowed_port_names_become_owned() {
    let borrowed = Port::new("COM3");
    let owned: Port<String> = borrowed.into_owned();
    assert_eq!(owned.as_str(), "COM3");
    let via_into: Port<String> = Port::new("COM4").into();
    assert_eq!(via_into.as_str(), "COM4");
}

#[test]
fn full_duplex_config_goes_straight_to_auto() {
    let auto = SerialConfig::new(NO_PORT)
        .with_baud_rate(BaudRate::B19200)
        .into_auto();
    assert_eq!(auto.baud_rate(), BaudRate::B19200);
}
