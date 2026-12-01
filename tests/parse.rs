use serial_stream::{BaudRate, DataBits, FlowControl, Parity, StopBits};
use std::fmt::Display;
use std::str::FromStr;

/// Every value's `Display` output must parse back to the same value.
fn round_trips<T: Display + FromStr + PartialEq + std::fmt::Debug>(values: &[T])
where
    T::Err: std::fmt::Debug,
{
    for value in values {
        let text = value.to_string();
        assert_eq!(&text.parse::<T>().unwrap(), value, "{text}");
    }
}

#[test]
fn display_round_trips() {
    round_trips(&[BaudRate::B9600, BaudRate::B115200, BaudRate::new(12345)]);
    round_trips(&[
        DataBits::Five,
        DataBits::Six,
        DataBits::Seven,
        DataBits::Eight,
    ]);
    round_trips(&[
        Parity::None,
        Parity::Even,
        Parity::Odd,
        Parity::Mark,
        Parity::Space,
    ]);
    round_trips(&[StopBits::One, StopBits::OnePointFive, StopBits::Two]);
    round_trips(&[
        FlowControl::None,
        FlowControl::Hardware,
        FlowControl::Software,
    ]);
}

#[test]
fn short_forms_and_case() {
    assert_eq!("E".parse::<Parity>().unwrap(), Parity::Even);
    assert_eq!(" Odd ".parse::<Parity>().unwrap(), Parity::Odd);
    assert_eq!(
        "one_point_five".parse::<StopBits>().unwrap(),
        StopBits::OnePointFive
    );
    assert_eq!(
        "RTS/CTS".parse::<FlowControl>().unwrap(),
        FlowControl::Hardware
    );
    assert_eq!(
        "xonxoff".parse::<FlowControl>().unwrap(),
        FlowControl::Software
    );
}

#[test]
fn bad_input_names_the_setting() {
    let err = "9".parse::<DataBits>().unwrap_err();
    assert!(err.to_string().contains("data bits"), "{err}");
    assert!("0".parse::<BaudRate>().is_err());
    assert!("fast".parse::<BaudRate>().is_err());
    assert!("x".parse::<Parity>().is_err());
    assert!("3".parse::<StopBits>().is_err());
}

#[test]
fn data_bits_as_u8() {
    assert_eq!(u8::from(DataBits::Seven), 7);
    assert_eq!(DataBits::try_from(5).unwrap(), DataBits::Five);
    assert!(DataBits::try_from(4).is_err());
}
