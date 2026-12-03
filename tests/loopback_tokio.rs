#![cfg(feature = "tokio")]
// Each `#[tokio::test]` runs on its own thread and runtime, so holding the
// blocking port lock across `.await` can't stall another task.
#![allow(clippy::await_holding_lock)]

mod common;

use serial_stream::tokio::{AsyncReadExt, AsyncWriteExt, SerialStream};
use std::io::ErrorKind;
use std::time::{Duration, Instant};
use tokio::time::timeout;

const LIMIT: Duration = Duration::from_secs(2);

/// A dropped tokio stream closes its port a moment later, once the runtime has
/// processed the cancelled read. The previous test's port may still be closing.
async fn open(name: &str) -> SerialStream {
    let deadline = Instant::now() + LIMIT;
    loop {
        match SerialStream::open(name) {
            Err(e) if e.kind() == ErrorKind::PermissionDenied && Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            result => return result.unwrap(),
        }
    }
}

#[tokio::test]
async fn round_trip() {
    let (_lock, (a, b)) = require_ports!();
    let mut tx = open(&a).await;
    let mut rx = open(&b).await;

    tx.write_all(b"hello").await.unwrap();
    tx.flush().await.unwrap();

    let mut buf = [0; 5];
    timeout(LIMIT, rx.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"hello");
}

#[tokio::test]
async fn split_echo() {
    let (_lock, (a, b)) = require_ports!();
    let (mut a_rx, mut a_tx) = open(&a).await.try_split().unwrap();
    let mut b = open(&b).await;

    let echo = tokio::spawn(async move {
        let mut buf = [0; 4];
        b.read_exact(&mut buf).await.unwrap();
        b.write_all(&buf).await.unwrap();
        b.flush().await.unwrap();
    });

    a_tx.write_all(b"ping").await.unwrap();
    let mut buf = [0; 4];
    timeout(LIMIT, a_rx.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"ping");
    echo.await.unwrap();
}

#[tokio::test]
async fn purge_drops_unread_data() {
    let (_lock, (a, b)) = require_ports!();
    let mut tx = open(&a).await;
    let mut rx = open(&b).await;

    tx.write_all(b"stale").await.unwrap();
    tx.flush_hardware().await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    rx.purge(serial_stream::Purge::Read).unwrap();

    tx.write_all(b"fresh").await.unwrap();
    tx.flush().await.unwrap();
    let mut buf = [0; 5];
    timeout(LIMIT, rx.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"fresh");
}

#[tokio::test]
async fn pending_read_can_be_cancelled() {
    let (_lock, (a, _b)) = require_ports!();
    let mut rx = open(&a).await;
    let result = timeout(Duration::from_millis(100), rx.read(&mut [0; 1])).await;
    assert!(result.is_err(), "read should still be pending");
}

#[tokio::test]
async fn line_wait_can_be_cancelled_and_reused() {
    let (_lock, (a, b)) = require_ports!();
    let app = open(&a).await;
    app.line_controls().set_dtr(false).unwrap();
    let gateway = open(&b).await;
    let controls = gateway.line_controls();

    // Drain events queued since the ports opened.
    while timeout(Duration::from_millis(100), controls.wait_line_change())
        .await
        .is_ok()
    {}

    // Dropping a pending wait cancels it...
    assert!(
        timeout(Duration::from_millis(200), controls.wait_line_change())
            .await
            .is_err()
    );

    // ...and the next wait still works.
    let waiting = controls.wait_line_change();
    tokio::time::sleep(Duration::from_millis(150)).await;
    app.line_controls().set_dtr(true).unwrap();
    let change = timeout(LIMIT, waiting).await.unwrap().unwrap();
    assert!(
        change.modem_status.dsr || change.modem_status.cd,
        "{change:?}"
    );
}
