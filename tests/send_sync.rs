#![cfg(feature = "tokio")]

//! Streams and halves must stay usable from other threads and tasks.

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn streams_are_send_and_sync() {
    assert_send_sync::<serial_stream::blocking::SerialStream>();
    assert_send_sync::<serial_stream::blocking::ReadHalf>();
    assert_send_sync::<serial_stream::blocking::WriteHalf>();
    assert_send_sync::<serial_stream::tokio::SerialStream>();
    assert_send_sync::<serial_stream::tokio::ReadHalf>();
    assert_send_sync::<serial_stream::tokio::WriteHalf>();
}
