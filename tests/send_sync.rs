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
    assert_send_sync::<serial_stream::blocking::LineControls>();
    assert_send_sync::<serial_stream::tokio::LineControls>();
    assert_send_sync::<serial_stream::blocking::LineControls<serial_stream::AutoHalfDuplex>>();
    assert_send_sync::<serial_stream::ModeChangeError<serial_stream::blocking::SerialStream>>();
}

/// Everything that wraps the port exposes its OS handle.
#[test]
fn ports_expose_their_os_handle() {
    #[cfg(unix)]
    fn assert_handle<T: std::os::fd::AsFd + std::os::fd::AsRawFd>() {}
    #[cfg(windows)]
    fn assert_handle<T: std::os::windows::io::AsHandle + std::os::windows::io::AsRawHandle>() {}

    assert_handle::<serial_stream::blocking::SerialStream>();
    assert_handle::<serial_stream::blocking::ReadHalf>();
    assert_handle::<serial_stream::blocking::WriteHalf>();
    assert_handle::<serial_stream::blocking::LineControls>();
    assert_handle::<serial_stream::tokio::SerialStream>();
    assert_handle::<serial_stream::tokio::ReadHalf>();
    assert_handle::<serial_stream::tokio::WriteHalf>();
    assert_handle::<serial_stream::tokio::LineControls>();
}
