mod common;

use serial_stream::blocking::{Read, SerialStream, Write};
use serial_stream::{ErrorKind, Port, Purge};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn lists_test_ports() {
    let (_lock, (a, b)) = require_ports!();
    let ports: Vec<Port<String>> = SerialStream::available_ports().unwrap().collect();
    let names: Vec<&str> = ports.iter().map(Port::as_str).collect();
    assert!(names.contains(&a.as_str()), "{a} missing from {names:?}");
    assert!(names.contains(&b.as_str()), "{b} missing from {names:?}");
}

#[test]
fn round_trip() {
    let (_lock, (a, b)) = require_ports!();
    let mut tx = SerialStream::open(a.as_str()).unwrap();
    let mut rx = SerialStream::open(b.as_str()).unwrap();
    rx.set_read_timeout(Duration::from_secs(2)).unwrap();

    tx.write_all(b"hello").unwrap();
    let mut buf = [0; 5];
    rx.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"hello");
}

#[test]
fn read_timeout_expires() {
    let (_lock, (a, _b)) = require_ports!();
    let mut rx = SerialStream::open(a.as_str()).unwrap();
    rx.set_read_timeout(Duration::from_millis(100)).unwrap();

    let start = Instant::now();
    let err = rx.read(&mut [0; 1]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::TimedOut);
    assert!(start.elapsed() >= Duration::from_millis(90));
}

#[test]
fn new_stream_has_no_timeouts() {
    let (_lock, (a, _b)) = require_ports!();
    let stream = SerialStream::open(a.as_str()).unwrap();
    assert_eq!(stream.read_timeout().unwrap(), None);
    assert_eq!(stream.write_timeout().unwrap(), None);
}

#[test]
fn zero_timeout_is_rejected() {
    let (_lock, (a, _b)) = require_ports!();
    let rx = SerialStream::open(a.as_str()).unwrap();
    let err = rx.set_read_timeout(Duration::ZERO).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

#[test]
fn split_halves_keep_separate_timeouts() {
    let (_lock, (a, _b)) = require_ports!();
    let (reader, writer) = SerialStream::open(a.as_str()).unwrap().try_split().unwrap();
    reader.set_read_timeout(Duration::from_millis(100)).unwrap();
    writer
        .set_write_timeout(Duration::from_millis(300))
        .unwrap();
    assert_eq!(
        reader.read_timeout().unwrap(),
        Some(Duration::from_millis(100))
    );
    assert_eq!(
        writer.write_timeout().unwrap(),
        Some(Duration::from_millis(300))
    );
}

#[test]
fn purge_wakes_blocked_reader() {
    let (_lock, (a, _b)) = require_ports!();
    let (mut reader, writer) = SerialStream::open(a.as_str()).unwrap().try_split().unwrap();

    let blocked = thread::spawn(move || reader.read(&mut [0; 1]));
    thread::sleep(Duration::from_millis(200));
    writer.purge(Purge::Read).unwrap();

    let err = blocked.join().unwrap().unwrap_err();
    assert_eq!(err.kind(), ErrorKind::ConnectionAborted);
}

#[test]
fn split_across_threads() {
    let (_lock, (a, b)) = require_ports!();
    let (mut a_rx, mut a_tx) = SerialStream::open(a.as_str()).unwrap().try_split().unwrap();
    let mut b = SerialStream::open(b.as_str()).unwrap();

    let echo = thread::spawn(move || {
        let mut buf = [0; 4];
        b.read_exact(&mut buf).unwrap();
        b.write_all(&buf).unwrap();
    });

    a_tx.write_all(b"ping").unwrap();
    let mut buf = [0; 4];
    a_rx.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"ping");
    echo.join().unwrap();
}

#[test]
fn buffer_counts() {
    let (_lock, (a, b)) = require_ports!();
    let mut tx = SerialStream::open(a.as_str()).unwrap();
    let mut rx = SerialStream::open(b.as_str()).unwrap();

    tx.write_all(b"12345").unwrap();
    tx.flush_hardware().unwrap();
    assert_eq!(tx.bytes_to_write().unwrap(), 0);

    // Give the bytes time to cross at 9600 baud (about 5 ms) and reach the driver.
    thread::sleep(Duration::from_millis(100));
    assert_eq!(rx.bytes_to_read().unwrap(), 5);

    let mut buf = [0; 5];
    rx.read_exact(&mut buf).unwrap();
    assert_eq!(rx.bytes_to_read().unwrap(), 0);
}

#[cfg(windows)]
#[test]
fn split_halves_share_one_handle() {
    use std::os::windows::io::AsRawHandle;
    let (_lock, (a, _b)) = require_ports!();
    let (reader, writer) = SerialStream::open(a.as_str()).unwrap().try_split().unwrap();
    assert!(!reader.as_raw_handle().is_null());
    assert_eq!(reader.as_raw_handle(), writer.as_raw_handle());
}
