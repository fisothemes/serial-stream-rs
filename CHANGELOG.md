# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0-alpha.2]

### Removed

- **Breaking:** read and write timeouts are no longer part of `SerialConfig`
  (`with_read_timeout`, `with_write_timeout`, `read_timeout()`,
  `write_timeout()`, and the `read_timeout_ms`/`write_timeout_ms` serde
  fields). They were ignored by async streams. Timeouts now work as they do
  for `TcpStream`: blocking streams start with none and have
  `set_read_timeout`/`set_write_timeout`, and async streams use
  `tokio::time::timeout`.

### Fixed

- The README's license badge pointed at a relative path, which docs.rs can't
  resolve. It now links to the LICENSE file on GitHub.

## [0.1.0-alpha.1]

First release. Windows only: on other platforms `open` returns
`ErrorKind::Unsupported`.

### Added

- Blocking `SerialStream` with `std::io::Read`/`Write`, read and write timeouts,
  and `flush_hardware` to wait until the driver has sent everything.
- `try_split` into `ReadHalf` and `WriteHalf` for full-duplex streams.
- `purge` to discard buffered data and wake a reader blocked on another thread
  with `ErrorKind::ConnectionAborted`.
- Direction typestates: `FullDuplex`, `HalfDuplex` with manual `set_rts`, and
  `AutoHalfDuplex` (RS-485 RTS toggling), with conversions on an open port.
- `bytes_to_read` and `bytes_to_write` on blocking streams and halves.
- `available_ports` to list the ports Windows knows about.
- `SerialConfig` builder with pyserial defaults.
- `FromStr` and `Display` for `BaudRate`, `DataBits`, `Parity`, `StopBits` and
  `FlowControl`, plus `u8` conversions for `DataBits`.
- `AsHandle` and `AsRawHandle` on every stream and half.
- `tokio` feature: async `SerialStream`, `ReadHalf` and `WriteHalf` with
  `AsyncRead`/`AsyncWrite`.
- `serde` feature: `Serialize`/`Deserialize` for `SerialConfig` and its setting
  types, with durations stored as milliseconds.

[Unreleased]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.2...HEAD
[0.1.0-alpha.2]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.1...v0.1.0-alpha.2
[0.1.0-alpha.1]: https://github.com/fisothemes/serial-stream-rs/releases/tag/v0.1.0-alpha.1
