mod common;

use serial_stream::blocking::{LineControls, Read, SerialStream, Write};
use serial_stream::{
    BaudRate, DataBits, ErrorKind, FlowControl, LineChange, Parity, SerialConfig, StopBits,
};
use std::thread;
use std::time::{Duration, Instant};

/// Long enough for a USB adapter to report a line change.
const SETTLE: Duration = Duration::from_millis(150);

/// Throws away line events queued before the test starts, such as the other
/// end raising DTR when it opened.
fn drain_events(controls: &LineControls) {
    while controls
        .wait_line_change(Duration::from_millis(100))
        .is_ok()
    {}
}

/// Waits up to 2 s for a change matching `found`, skipping spurious wake-ups.
fn wait_for(
    controls: &LineControls,
    what: &str,
    found: impl Fn(&LineChange) -> bool,
) -> LineChange {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let change = controls
            .wait_line_change(left.max(Duration::from_millis(1)))
            .unwrap_or_else(|e| panic!("{what} didn't arrive within 2 s: {e}"));
        if found(&change) {
            return change;
        }
    }
}

#[test]
fn dtr_shows_on_the_other_end() {
    let (_lock, (a, b)) = require_ports!();
    let app = SerialStream::open(&a).unwrap();
    let gateway = SerialStream::open(&b).unwrap();

    for level in [true, false, true] {
        app.line_controls().set_dtr(level).unwrap();
        thread::sleep(SETTLE);
        let lines = gateway.line_controls().modem_status().unwrap();
        // Null-modem cables wire DTR to DSR, CD or both.
        assert_eq!(lines.dsr || lines.cd, level, "DTR {level}: {lines:?}");
    }
}

#[test]
fn rts_shows_as_cts() {
    let (_lock, (a, b)) = require_ports!();
    let app = SerialStream::open(&a).unwrap();
    let gateway = SerialStream::open(&b).unwrap();

    for level in [false, true, false] {
        app.line_controls().set_rts(level).unwrap();
        thread::sleep(SETTLE);
        let lines = gateway.line_controls().modem_status().unwrap();
        assert_eq!(lines.cts, level, "RTS {level}: {lines:?}");
    }
}

#[test]
fn settings_read_back() {
    let (_lock, (a, _b)) = require_ports!();
    let stream = SerialStream::open(&a).unwrap();
    let controls = stream.line_controls();

    assert_eq!(
        controls.baud_rate().unwrap(),
        BaudRate::B9600,
        "default from the config"
    );

    controls.set_baud_rate(BaudRate::B115200).unwrap();
    controls.set_data_bits(DataBits::Seven).unwrap();
    controls.set_parity(Parity::Even).unwrap();
    controls.set_stop_bits(StopBits::Two).unwrap();
    controls.set_flow_control(FlowControl::Software).unwrap();

    assert_eq!(controls.baud_rate().unwrap(), BaudRate::B115200);
    assert_eq!(controls.data_bits().unwrap(), DataBits::Seven);
    assert_eq!(controls.parity().unwrap(), Parity::Even);
    assert_eq!(controls.stop_bits().unwrap(), StopBits::Two);
    assert_eq!(controls.flow_control().unwrap(), FlowControl::Software);
}

#[test]
fn data_flows_after_a_baud_change() {
    let (_lock, (a, b)) = require_ports!();
    let mut tx = SerialStream::open(&a).unwrap();
    let mut rx = SerialStream::open(&b).unwrap();
    rx.set_read_timeout(Duration::from_secs(2)).unwrap();

    tx.line_controls().set_baud_rate(BaudRate::B115200).unwrap();
    rx.line_controls().set_baud_rate(BaudRate::B115200).unwrap();

    tx.write_all(b"faster").unwrap();
    let mut buf = [0; 6];
    rx.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"faster");
}

#[test]
fn wait_wakes_on_dtr_from_another_thread() {
    let (_lock, (a, b)) = require_ports!();
    let app = SerialStream::open(&a).unwrap();
    app.line_controls().set_dtr(false).unwrap();
    let gateway = SerialStream::open(&b).unwrap();

    // The mirroring pattern: a cloned LineControls waits on its own thread.
    let watcher = gateway.line_controls().clone();
    drain_events(&watcher);
    let waiting = thread::spawn(move || {
        wait_for(&watcher, "the DTR change", |c| {
            c.modem_status.dsr || c.modem_status.cd
        })
    });

    thread::sleep(SETTLE);
    app.line_controls().set_dtr(true).unwrap();
    let change = waiting.join().unwrap();
    assert!(change.modem_status.dsr || change.modem_status.cd);
}

#[test]
fn wait_times_out() {
    let (_lock, (a, _b)) = require_ports!();
    let stream = SerialStream::open(&a).unwrap();
    drain_events(stream.line_controls());

    let start = Instant::now();
    let err = stream
        .line_controls()
        .wait_line_change(Duration::from_millis(200))
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::TimedOut);
    assert!(start.elapsed() >= Duration::from_millis(190));
}

/// Fails on adapters that accept a break request without sending one. The
/// CH340 does this: `set_break` succeeds and the line never goes low.
#[test]
fn break_is_reported() {
    let (_lock, (a, b)) = require_ports!();
    let app = SerialStream::open(&a).unwrap();
    let gateway = SerialStream::open(&b).unwrap();
    let watcher = gateway.line_controls().clone();
    drain_events(&watcher);
    let waiting = thread::spawn(move || {
        wait_for(
            &watcher,
            "a break (some adapters, such as the CH340, accept set_break but never send one)",
            |c| c.break_received,
        )
    });

    thread::sleep(SETTLE);
    app.line_controls().set_break(true).unwrap();
    thread::sleep(SETTLE);
    app.line_controls().set_break(false).unwrap();

    assert!(waiting.join().unwrap().break_received);
}

#[test]
fn rts_is_refused_under_hardware_flow_control() {
    let (_lock, (a, _b)) = require_ports!();
    let config = SerialConfig::new(&a).with_flow_control(FlowControl::Hardware);
    let stream = SerialStream::open(config).unwrap();

    let err = stream.line_controls().set_rts(true).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);

    // Turning flow control off gives RTS back.
    stream
        .line_controls()
        .set_flow_control(FlowControl::None)
        .unwrap();
    stream.line_controls().set_rts(true).unwrap();
}

#[test]
fn hardware_flow_is_refused_in_half_duplex() {
    let (_lock, (a, _b)) = require_ports!();
    let bus = SerialStream::open(SerialConfig::new(&a).into_half_duplex()).unwrap();
    let err = bus
        .line_controls()
        .set_flow_control(FlowControl::Hardware)
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

#[test]
fn mode_change_waits_for_cloned_controls() {
    let (_lock, (a, _b)) = require_ports!();
    let bus = SerialStream::open(SerialConfig::new(&a).into_half_duplex()).unwrap();
    let _copy = bus.line_controls().clone();

    let err = bus.try_into_auto().unwrap_err();
    assert_eq!(err.kind(), ErrorKind::ResourceBusy);
}

#[test]
fn mode_change_works_once_copies_are_gone() {
    let (_lock, (a, _b)) = require_ports!();
    let bus = SerialStream::open(SerialConfig::new(&a).into_half_duplex()).unwrap();
    {
        let _copy = bus.line_controls().clone();
    }

    let auto = bus.try_into_auto().unwrap();
    let manual = auto.try_into_manual().unwrap();
    manual.line_controls().set_rts(true).unwrap();
}

#[test]
fn halves_share_line_controls() {
    let (_lock, (a, _b)) = require_ports!();
    let (reader, writer) = SerialStream::open(&a).unwrap().try_split().unwrap();
    writer
        .line_controls()
        .set_baud_rate(BaudRate::B57600)
        .unwrap();
    assert_eq!(
        reader.line_controls().baud_rate().unwrap(),
        BaudRate::B57600
    );
}
