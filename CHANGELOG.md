# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Documentation

- README: the half-duplex types stop your own program from reading and writing
  at the same time, not other devices on the bus from sending. The README
  said you didn't need to worry about bus collisions, which was wrong.

## [0.1.0-alpha.8]

### Added

- Examples `17_find_port` (open an adapter by serial number or USB IDs),
  `18_hex_monitor` (hex and text dump with timestamps), `19_command_retry`
  (commands with reply timeouts and retries), `20_tokio_tcp_bridge` (a
  serial port over TCP, like `ser2net`) and `21_toml_config` (port settings
  from a TOML file).
- Example `16_throughput`: measures a pair of ports in large writes and in
  one-byte writes, checking every byte.
- Tests `hardware_flow_can_be_turned_off` and `software_flow_can_be_turned_off`:
  bytes held back by flow control must go out once it's turned off.
- Test `rs485_mode_raises_rts_while_sending`: checks the driver really drives
  RTS in RS-485 mode, by watching CTS on the other end of a null modem. It
  skips on ports without RS-485 mode.

### Changed

- Errors from `open` name the port, such as `COM9: The system cannot find
  the file specified`, so with two ports you can tell which name was wrong.
  The error kind is unchanged, and the original error, with its OS error
  code, is reachable through `std::error::Error::source`.

### Fixed

- macOS: flow control works with FTDI adapters. macOS applies it but never
  reports it, so the read-back refused it, and any later settings change
  turned it off. The port now remembers the flow control asked for. Turning
  flow control off on an open port was also ignored by the driver unless the
  speed changed in the same call, so applying settings now steps through two
  classic speeds before setting the real one.
- macOS: closing a port no longer throws away bytes still waiting to be
  sent. A non-blocking terminal on macOS drops its unsent output when it
  closes, so the port is made blocking just before the close, which then
  waits for the bytes to go out. Found with the `split_across_threads` test,
  which froze on FTDI adapters because the echoed reply was lost.

### Documentation

- Writing: on Windows, each `write` is one USB transfer on a USB adapter, so
  batch small writes or use a `BufWriter`. Measured on FTDI at 921600 baud:
  one-byte writes reach 20% of the line rate on Windows, and 97% on Linux
  and macOS, which group small writes.
- macOS: after many small writes, Apple's FTDI driver can take up to 30 s to
  report its output sent, which delays closing the port and
  `flush_hardware`.
- Windows: FTDI's driver accepts RS-485 toggle mode but ignores it. The
  RS-485 test's failure messages now say so.
- RS-232 adapters rarely carry more than about 1 Mbaud.
- macOS: `purge` may not discard bytes already handed to the adapter.
- macOS: `wait_line_change` never reports breaks, and `break_is_reported`
  skips there.
- Docs and examples cover macOS alongside Windows and Linux: port names,
  locations, RS-485 support, how ports close, and which virtual pairs the
  examples work with.

## [0.1.0-alpha.7]

### Added

- macOS: `available_ports` lists serial ports from IOKit as `/dev/cu.*` paths,
  with vendor and product IDs, serial number, manufacturer, product name, USB
  location and interface for USB adapters.
- macOS: the blocking and tokio streams, line settings (any baud rate the
  driver accepts), DTR, RTS, break, modem status and `wait_line_change`.
  Mark and space parity and RS-485 mode return `Unsupported`; macOS has
  neither.
  Data and settings are tested on hardware; line changes, break and flow
  control aren't yet, as the CH340 adapters used for testing don't support
  them on macOS.

### Changed

- After applying settings, at `open` and in every `set_*`, the crate reads
  them back. A driver that silently ignored one, such as mark parity or
  hardware flow control it can't do, now fails with `Unsupported` naming the
  setting, instead of leaving the port sending the wrong framing. The baud
  rate may differ by 2.5%.

### Documentation

- `set_baud_rate` applies at once, including to bytes still waiting to be
  sent; call `flush_hardware` first to finish them at the old speed.
- Linux: some CH340 adapters never report modem-line changes. This was
  described before as a virtual-machine problem; it happens on real hardware
  too.

## [0.1.0-alpha.6]

### Added

- `SerialConfig<P, FullDuplex>::into_auto`, so a full-duplex config can go
  straight to RS-485 mode like the other direction changes.
- `From<Port<&str>> for Port<String>`.
- Linux: 1.5 stop bits, with 5 data bits.
- Unix: `AsFd` and `AsRawFd` for every stream, half and `LineControls`,
  matching `AsHandle` and `AsRawHandle` on Windows.

### Changed

- `try_into_auto`, `try_into_manual` and their `TryFrom` impls return a
  `ModeChangeError` on failure, which holds the stream, still open in its old
  mode, along with the error. Before, a failed switch closed the port. It
  converts into `io::Error`, so `?` still works.

- A baud rate of 0 fails with `InvalidInput` at `open` and in
  `set_baud_rate`, on every platform. Linux treats 0 as "hang up".
- Stop bits are checked against data bits at `open` and when either changes:
  1.5 stop bits needs 5 data bits, and 5 data bits can't have 2 stop bits.
  Both fail with `InvalidInput` on every platform, before the driver sees
  them.
- `DataBits` variants are declared from `Five` to `Eight`, so the derived
  ordering follows the number of bits. `Eight` is still the default.
- `Port::to_owned` is renamed `into_owned`. The old name hid the standard
  `ToOwned::to_owned`, which returns a `Port<&str>`.
- Windows: a read timeout changed during a read applies from the next read,
  as on Linux.

### Documentation

- The tokio stream: `purge` doesn't stop a write still waiting to be
  accepted (drop its future instead); `shutdown` only flushes; a mode switch
  right after dropping a line wait can briefly fail with `ResourceBusy`.
- Write timeouts name their error kind; `flush_hardware` explains how to use
  it through a `BufWriter`.

## [0.1.0-alpha.5]

### Added

- Linux: `available_ports` lists serial ports from sysfs, with vendor and
  product IDs, serial number, manufacturer, product name, USB location and
  interface for USB adapters.
- Linux: the blocking stream. `open` locks the port so it opens once at a
  time; read, write, timeouts, purge (which wakes a read or write blocked on
  another thread), buffer counts and `flush_hardware` work as on Windows. Any
  baud rate the adapter accepts can be used.
- Linux: line settings, DTR, RTS, break, modem status and `wait_line_change`
  through `LineControls`.
- Linux: the tokio stream, registered with tokio's reactor. Dropping it
  closes the port at once.
- Linux: `AutoHalfDuplex` uses the driver's RS-485 mode, including delays,
  inverted RTS and bus termination. Ports whose driver has no RS-485 mode
  return `Unsupported`. Not yet tested on a port that has RS-485 mode.
- Linux: `open` without permission says which group to join, instead of a
  plain "Permission denied".

### Changed

- The `tokio` feature needs tokio 1.53.3 or later, for `AsyncFd::register`.

## [0.1.0-alpha.4]

### Fixed

- Windows: changing a line setting (baud rate, parity, flow control and so on)
  no longer undoes DTR and RTS levels set with `set_dtr` and `set_rts`. Every
  settings change now puts both lines back to the levels you last set.
- Windows: turning hardware flow control off returns RTS to the level you last
  set, instead of leaving it high.

### Changed

- Internal: one shared port type on Windows holds the handle, the last-set DTR
  and RTS levels and the line-wait lock, for the blocking and tokio streams
  alike.
- Internal: the blocking and tokio streams and their halves share one
  definition of the code that's the same for both.
- Docs: how to use the crate with async runtimes other than tokio.
- Docs: opening a port raises DTR, which restarts many Arduino-style boards;
  read timeouts apply to each `read`, not to a whole `read_exact`; writes wait
  forever when nothing takes the data, such as on a com0com pair whose other
  end is closed.
- The tokio relay example gives up on writes nobody takes within 2 seconds,
  instead of stalling.

## [0.1.0-alpha.3]

### Added

- `LineControls`, from `line_controls()` on every stream and split half
  (blocking and tokio). Clone it to use from another thread or task; every copy
  controls the same port.
  - Change baud rate, data bits, parity, stop bits and flow control on an
    open port, and read each back from the driver.
  - `set_dtr`, `set_rts` and `set_break`.
  - `modem_status()` returns CTS, DSR, RI and CD as a `ModemStatus`.
  - `wait_line_change()` waits for a modem line change or a break and returns
    a `LineChange`. Blocking takes a timeout; tokio is `async` and cancelled by
    dropping it.
- `set_rts` now also works on full-duplex streams, unless hardware flow
  control owns RTS.
- Example `09_line_controls`.
- Example `14_tokio_relay`: a transparent relay between two ports that
  mirrors DTR, RTS and breaks both ways and taps the traffic without slowing
  it, the core of a serial gateway.
- Example `15_tokio_framed_protocol`: a custom codec for `STX payload ETX
  checksum` frames that resyncs after noise and drops corrupted, cut-off or
  oversized frames.
- README note: some USB adapters (the CH340, for one) accept `set_break`
  without sending a break.

### Changed

- **Breaking:** `SerialStream<HalfDuplex>::set_rts` moved to
  `line_controls().set_rts()`.
- **Breaking:** `try_into_auto` and `try_into_manual` fail with
  `ErrorKind::ResourceBusy` while cloned `LineControls` exist, so an old copy
  can't keep driving RTS in the wrong mode.

## [0.1.0-alpha.2]

### Added

- `PortInfo`, `PortKind` and `UsbInfo`: port listings now include a
  description and, for USB adapters, the vendor and product IDs, serial
  number, manufacturer, product name, location and interface number. With the
  `serde` feature they serialize too.
- Unplugging an adapter now fails every call on its open stream with
  `ErrorKind::NotConnected` ("serial device disconnected") instead of
  Windows' "Access is denied" (`PermissionDenied`).
- Example `07_reconnect`: waiting for an unplugged adapter and reopening it.
- Examples `08_delimited_messages` and `13_tokio_codec`: reading
  delimiter-framed messages with `BufReader::read_until` and tokio-util codecs.

### Changed

- **Breaking:** `SerialStream::available_ports` (blocking and tokio) is
  replaced by the free function `serial_stream::available_ports()`, which
  returns `Vec<PortInfo>` instead of an iterator of `Port<P>`.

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

[Unreleased]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.8...HEAD
[0.1.0-alpha.8]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.7...v0.1.0-alpha.8
[0.1.0-alpha.7]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.6...v0.1.0-alpha.7
[0.1.0-alpha.6]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.5...v0.1.0-alpha.6
[0.1.0-alpha.5]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.4...v0.1.0-alpha.5
[0.1.0-alpha.4]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.3...v0.1.0-alpha.4
[0.1.0-alpha.3]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.2...v0.1.0-alpha.3
[0.1.0-alpha.2]: https://github.com/fisothemes/serial-stream-rs/compare/v0.1.0-alpha.1...v0.1.0-alpha.2
[0.1.0-alpha.1]: https://github.com/fisothemes/serial-stream-rs/releases/tag/v0.1.0-alpha.1
