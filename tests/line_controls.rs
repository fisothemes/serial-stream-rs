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
fn invalid_settings_are_refused_and_change_nothing() {
    let (_lock, (a, _b)) = require_ports!();
    let stream = SerialStream::open(&a).unwrap();
    let controls = stream.line_controls();

    let err = controls.set_baud_rate(BaudRate::new(0)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    let err = controls.set_stop_bits(StopBits::OnePointFive).unwrap_err();
    assert_eq!(
        err.kind(),
        ErrorKind::InvalidInput,
        "1.5 stop bits with 8 data bits"
    );
    controls.set_stop_bits(StopBits::Two).unwrap();
    let err = controls.set_data_bits(DataBits::Five).unwrap_err();
    assert_eq!(
        err.kind(),
        ErrorKind::InvalidInput,
        "5 data bits with 2 stop bits"
    );

    assert_eq!(controls.baud_rate().unwrap(), BaudRate::B9600);
    assert_eq!(controls.data_bits().unwrap(), DataBits::Eight);
    assert_eq!(controls.stop_bits().unwrap(), StopBits::Two);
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
    // A scoped thread is joined even if the test panics, so the port isn't
    // still open when the next test takes the lock.
    let change = thread::scope(|scope| {
        let waiting = scope.spawn(move || {
            wait_for(&watcher, "the DTR change", |c| {
                c.modem_status.dsr || c.modem_status.cd
            })
        });

        thread::sleep(SETTLE);
        app.line_controls().set_dtr(true).unwrap();
        // Re-raise the waiter's own panic, so its message is the one shown.
        waiting
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    });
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

/// Fails on adapters that can't send a break. On the CH340, `set_break`
/// sometimes succeeds without the line going low, and sometimes fails with OS
/// error 31.
#[test]
fn break_is_reported() {
    let (_lock, (a, b)) = require_ports!();
    if cfg!(target_os = "macos") {
        eprintln!("skipped: line waits on macOS compare levels, so they can't see a break");
        return;
    }
    let app = SerialStream::open(&a).unwrap();
    let gateway = SerialStream::open(&b).unwrap();
    let watcher = gateway.line_controls().clone();
    drain_events(&watcher);
    // Scoped, like the DTR test, so a failure here can't leak the open port
    // into the next test.
    let change = thread::scope(|scope| {
        let waiting = scope.spawn(move || {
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
        // Re-raise the waiter's own panic, so its message is the one shown.
        waiting
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    });
    assert!(change.break_received);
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

/// Bytes held back by flow control must go out once it's turned off.
fn check_flow_turns_off(flow: FlowControl, hold: impl FnOnce(&mut SerialStream)) {
    let (_lock, (a, b)) = require_ports!();
    // RTS low on the other end holds back hardware flow control.
    let mut gateway = SerialStream::open(SerialConfig::new(&b).with_rts(false)).unwrap();
    let mut app = SerialStream::open(SerialConfig::new(&a).with_flow_control(flow)).unwrap();
    hold(&mut gateway);
    thread::sleep(SETTLE);

    // Drivers without a send buffer, such as com0com's, hold the write itself
    // until the bytes go out, so it runs on its own thread. The timeout ends
    // it if turning flow control off doesn't work.
    app.set_write_timeout(Duration::from_secs(2)).unwrap();
    let controls = app.line_controls().clone();
    thread::scope(|scope| {
        // 50 bytes take about 52 ms at 9600 baud.
        let writing = scope.spawn(move || app.write_all(&[0x55; 50]));
        thread::sleep(Duration::from_millis(300));
        assert_eq!(
            gateway.bytes_to_read().unwrap(),
            0,
            "{flow:?} flow control didn't hold the bytes back"
        );

        controls.set_flow_control(FlowControl::None).unwrap();
        writing.join().unwrap().unwrap_or_else(|e| {
            panic!("the write stayed held after {flow:?} flow control was turned off: {e}")
        });
    });
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        gateway.bytes_to_read().unwrap(),
        50,
        "the bytes didn't go out after {flow:?} flow control was turned off"
    );
}

#[test]
fn hardware_flow_can_be_turned_off() {
    check_flow_turns_off(FlowControl::Hardware, |_| {});
}

#[test]
fn software_flow_can_be_turned_off() {
    // XOFF from the other end holds back software flow control.
    check_flow_turns_off(FlowControl::Software, |gateway| {
        gateway.write_all(&[0x13]).unwrap();
    });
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
    let copy = bus.line_controls().clone();

    let err = bus.try_into_auto().unwrap_err();
    assert_eq!(err.kind(), ErrorKind::ResourceBusy);

    // The failed switch gives the stream back, still open and usable.
    let bus = err.into_stream();
    bus.line_controls().set_rts(true).unwrap();
    drop(copy);
    let auto = match bus.try_into_auto() {
        Ok(auto) => auto,
        // Ports without RS-485 mode stop here; the busy check is what's tested.
        Err(err) if err.kind() == ErrorKind::Unsupported => return,
        Err(err) => panic!("{err}"),
    };
    drop(auto);
}

#[test]
fn mode_change_works_once_copies_are_gone() {
    let (_lock, (a, _b)) = require_ports!();
    let bus = SerialStream::open(SerialConfig::new(&a).into_half_duplex()).unwrap();
    {
        let _copy = bus.line_controls().clone();
    }

    let auto = match bus.try_into_auto() {
        Ok(auto) => auto,
        // On Linux, only some UART drivers have an RS-485 mode; PC UARTs and
        // most USB adapters don't.
        Err(err) if err.kind() == ErrorKind::Unsupported => {
            eprintln!("skipped: {a} has no RS-485 mode ({err})");
            return;
        }
        Err(err) => panic!("{err}"),
    };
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

/// A settings change rewrites the port's stored settings. It must not bring
/// back a DTR level you changed by hand (serial2 #70).
#[test]
fn dtr_survives_a_settings_change() {
    let (_lock, (a, b)) = require_ports!();
    let app = SerialStream::open(&a).unwrap();
    let gateway = SerialStream::open(&b).unwrap();

    app.line_controls().set_dtr(false).unwrap();
    thread::sleep(SETTLE);
    let before = gateway.line_controls().modem_status().unwrap();
    assert!(
        !(before.dsr || before.cd),
        "DTR should start low: {before:?}"
    );

    app.line_controls().set_baud_rate(BaudRate::B19200).unwrap();
    thread::sleep(SETTLE);
    let after = gateway.line_controls().modem_status().unwrap();
    assert!(
        !(after.dsr || after.cd),
        "changing the baud rate raised DTR again: {after:?}"
    );
}

/// The same for RTS.
#[test]
fn rts_survives_a_settings_change() {
    let (_lock, (a, b)) = require_ports!();
    let app = SerialStream::open(&a).unwrap();
    let gateway = SerialStream::open(&b).unwrap();

    app.line_controls().set_rts(false).unwrap();
    thread::sleep(SETTLE);
    assert!(
        !gateway.line_controls().modem_status().unwrap().cts,
        "RTS should start low"
    );

    app.line_controls().set_parity(Parity::Even).unwrap();
    thread::sleep(SETTLE);
    let after = gateway.line_controls().modem_status().unwrap();
    assert!(
        !after.cts,
        "changing the parity raised RTS again: {after:?}"
    );
}

/// The other direction: a line raised by hand stays high too.
#[test]
fn raised_lines_survive_a_settings_change() {
    let (_lock, (a, b)) = require_ports!();
    let config = SerialConfig::new(&a).with_dtr(false).with_rts(false);
    let app = SerialStream::open(config).unwrap();
    let gateway = SerialStream::open(&b).unwrap();

    app.line_controls().set_dtr(true).unwrap();
    app.line_controls().set_rts(true).unwrap();
    app.line_controls().set_stop_bits(StopBits::Two).unwrap();
    thread::sleep(SETTLE);
    let after = gateway.line_controls().modem_status().unwrap();
    assert!(
        after.dsr || after.cd,
        "changing stop bits dropped DTR: {after:?}"
    );
    assert!(after.cts, "changing stop bits dropped RTS: {after:?}");
}

/// In RS-485 mode the driver raises RTS only while sending. Through the null
/// modem that shows up as CTS on the other port: low at rest, high during the
/// send, low again after.
///
/// Skips on ports without RS-485 mode (on Linux, most UARTs and every USB
/// adapter; macOS has none). Fails on drivers that accept the mode but never
/// switch RTS, which some USB adapters do.
#[test]
fn rs485_mode_raises_rts_while_sending() {
    let (_lock, (a, b)) = require_ports!();
    let watcher = SerialStream::open(&b).unwrap();
    let config = SerialConfig::new(a.as_str()).into_auto();
    let mut sender = match SerialStream::open(config) {
        Ok(sender) => sender,
        Err(err) if err.kind() == ErrorKind::Unsupported => {
            eprintln!("skipped: {a} has no RS-485 mode ({err})");
            return;
        }
        Err(err) => panic!("{err}"),
    };
    let watch = watcher.line_controls();
    drain_events(watch);
    assert!(
        !watch.modem_status().unwrap().cts,
        "RTS should be low while idle in RS-485 mode; if it's high, the driver \
         accepted the mode but ignores it (FTDI's Windows driver does this)"
    );

    // 64 bytes at 9600 baud take about 67 ms on the wire: long enough for a
    // line wait, which checks every 10 ms on Linux and macOS, to see.
    let changes = thread::scope(|scope| {
        let watching = scope.spawn(|| {
            let mut changes = Vec::new();
            while let Ok(change) = watch.wait_line_change(Duration::from_millis(500)) {
                changes.push(change.modem_status.cts);
            }
            changes
        });
        thread::sleep(SETTLE);
        sender.write_all(&[0x55; 64]).unwrap();
        sender.flush_hardware().unwrap();
        watching
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    });

    assert!(
        changes.contains(&true),
        "CTS never went high while sending: the driver accepted RS-485 mode but \
         didn't switch RTS (FTDI's Windows driver does this). Changes seen: {changes:?}"
    );
    assert!(
        !watch.modem_status().unwrap().cts,
        "RTS should drop again after sending"
    );
}
