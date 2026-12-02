#![cfg(feature = "serde")]

use serial_stream::{
    AutoHalfDuplex, BaudRate, DataBits, FlowControl, FullDuplex, HalfDuplex, Parity, SerialConfig,
    StopBits,
};
use std::time::Duration;

fn full() -> SerialConfig<String> {
    SerialConfig::new("COM3".to_owned())
        .with_baud_rate(BaudRate::B115200)
        .with_data_bits(DataBits::Seven)
        .with_parity(Parity::Even)
        .with_stop_bits(StopBits::Two)
        .with_flow_control(FlowControl::Software)
        .with_dtr(false)
}

fn assert_same(a: &impl std::fmt::Debug, b: &impl std::fmt::Debug) {
    // `SerialConfig` has no `PartialEq`, but its `Debug` output covers every field.
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

#[test]
fn full_duplex_toml_round_trip() {
    let config = full();
    let text = toml::to_string(&config).unwrap();
    assert!(text.contains("data_bits = 7"), "{text}");
    assert!(text.contains("parity = \"even\""), "{text}");
    assert!(!text.contains("timeout"), "timeouts aren't config: {text}");

    let back: SerialConfig<String, FullDuplex> = toml::from_str(&text).unwrap();
    assert_same(&config, &back);
}

#[test]
fn half_duplex_json_round_trip() {
    let config = full().into_half_duplex();
    let text = serde_json::to_string(&config).unwrap();
    let back: SerialConfig<String, HalfDuplex> = serde_json::from_str(&text).unwrap();
    assert_same(&config, &back);
}

#[test]
fn auto_half_duplex_settings_sit_alongside_the_rest() {
    let config = full()
        .into_half_duplex()
        .into_auto()
        .with_delay_before_send(Duration::from_millis(2))
        .with_terminate_bus(true);
    let text = toml::to_string(&config).unwrap();
    assert!(text.contains("delay_before_send_ms = 2"), "{text}");
    assert!(text.contains("terminate_bus = true"), "{text}");

    let back: SerialConfig<String, AutoHalfDuplex> = toml::from_str(&text).unwrap();
    assert_same(&config, &back);
}

#[test]
fn only_port_is_required() {
    let config: SerialConfig<String> = toml::from_str(r#"port = "COM3""#).unwrap();
    assert_same(&config, &SerialConfig::new("COM3".to_owned()));
    assert!(config.dtr() && config.rts(), "DTR and RTS default high");
}

#[test]
fn bad_data_bits_are_rejected() {
    let err = toml::from_str::<SerialConfig<String>>("port = \"COM3\"\ndata_bits = 9").unwrap_err();
    assert!(err.to_string().contains("5 to 8"), "{err}");
}

#[test]
fn port_info_json_round_trip() {
    let json = r#"[
        {"name":"COM3","description":"USB-SERIAL CH340 (COM3)","kind":{"type":"usb","vid":6790,"pid":29987,
         "serial_number":null,"manufacturer":"wch.cn","product":"USB Serial",
         "location":"PCIROOT(0)#PCI(1400)#USBROOT(0)#USB(2)","interface":null}},
        {"name":"CNCA0","description":null,"kind":{"type":"unknown"}}
    ]"#;
    let ports: Vec<serial_stream::PortInfo> = serde_json::from_str(json).unwrap();

    let usb = ports[0].usb().expect("first port is USB");
    assert_eq!((usb.vid, usb.pid), (0x1A86, 0x7523));
    assert!(ports[1].usb().is_none());

    let again: Vec<serial_stream::PortInfo> =
        serde_json::from_str(&serde_json::to_string(&ports).unwrap()).unwrap();
    assert_eq!(ports, again);
}
