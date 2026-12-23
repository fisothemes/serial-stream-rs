[![Crates.io](https://img.shields.io/crates/v/serial-stream.svg)](https://crates.io/crates/serial-stream)
[![Documentation](https://docs.rs/serial-stream/badge.svg)](https://docs.rs/serial-stream)
[![CI](https://github.com/fisothemes/serial-stream-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/fisothemes/serial-stream-rs/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/fisothemes/serial-stream-rs/blob/master/LICENSE)


# Serial Stream

A simple, ergonomic, idiomatic Rust serial port library. Serial ports behave like `std::net::TcpStream`: open, read, write, split into halves, and interrupt a blocked reader from another thread. Blocking and tokio streams share the same API.

> **Alpha:** Windows, Linux and macOS. The BSDs aren't supported yet. APIs may change between alpha releases.

## Installation

```toml
[dependencies]
serial-stream = "0.1.0-alpha.8"
```

### Features

- `tokio`: async streams in `serial_stream::tokio`.
- `serde`: `Serialize`/`Deserialize` for `SerialConfig`, its setting types and `PortInfo`, so a config can be saved to and loaded from TOML, JSON or any other serde format. Only `port` is required when loading; RS-485 delays are stored in milliseconds (`delay_before_send_ms = 2`).

## Usage

### Finding Available Ports

You can query the operating system for available serial ports. Each one comes with whatever hardware details the OS reports, such as the USB vendor and product IDs, serial number and description.

```rust,no_run
use serial_stream::Result;

fn main() -> Result<()> {
    for port in serial_stream::available_ports()? {
        match port.usb() {
            Some(usb) => println!("{}: USB {:04X}:{:04X}", port.name, usb.vid, usb.pid),
            None => println!("{}", port.name),
        }
    }

    Ok(())
}
```

USB adapters without a serial number (CH340s, for example) can be told apart by `usb.location`, which stays the same as long as each adapter stays in the same USB socket.

### Basic Read and Write

It's easy to open a serial port, then send and receive data.

```rust,no_run
use serial_stream::{Result, blocking::{Read, Write, SerialStream}};
use std::time::Duration;

fn main() -> Result<()> {
    let mut stream = SerialStream::open("COM3")?;

    // A new stream has no timeout, so without this a silent device would block forever.
    stream.set_read_timeout(Duration::from_secs(1))?;

    stream.write_all(b"AT\r\n")?;

    let mut buf = [0;64];
    let n = stream.read(&mut buf)?;

    println!("Received: {:?}", &buf[..n]);

    Ok(())
}
```

The read timeout applies to each `read` call. `read_exact` makes several reads, so it can take longer than the timeout, and if one of them times out, the bytes it already read are lost. For a message of known length, read into your own buffer until it's full.

Each `write` is one call to the driver. On Windows, a USB adapter's driver turns each call into its own USB transfer: on an FTDI adapter at 921600 baud, sending one byte per `write` reached only 20% of the line speed, against 99% for large writes. Linux and macOS queue small writes and group them, so the same adapter reached 97% on both. Build each message in one buffer, or wrap the stream in a `BufWriter`, and it's fast everywhere.

### Reading Lines and Splitting Streams

For complex applications, you can simply split a `FullDuplex` stream into independent read and write halves. You can then integrate these with standard library tools like `BufReader` or `Send` them to another thread.

```rust,no_run
use serial_stream::{Result, BaudRate, blocking::SerialStream};
use std::io::{BufRead, BufReader, Write};

fn main() -> Result<()> {
    let stream = SerialStream::open(("COM3", BaudRate::B38400))?;

    // Split into owned halves for lock-free concurrency.
    let (reader, mut writer) = stream.try_split()?;

    let mut reader = BufReader::new(reader);
    let mut line = String::new();

    writer.write_all(b"Hello, world!\r\n")?;
    reader.read_line(&mut line)?;

    println!("Device says: {}", line);

    Ok(())
}
```

### Advanced Configuration

If you need specific settings like hardware flow control, parity, or data terminal readiness, you can use the `SerialConfig` struct to build your configuration and pass it into the `SerialStream::open` method. The default configuration is the same as the python [`serial`](https://pyserial.readthedocs.io/en/latest/pyserial_api.html) library's.

By default, opening a port raises DTR, and many Arduino-style boards restart when it does. Add `.with_dtr(false)` to leave the board running.

```rust,no_run
use serial_stream::{
    BaudRate, FlowControl, Parity, Result, SerialConfig, 
    blocking::SerialStream
};
use std::time::Duration;

fn main() -> Result<()> {
    let config = SerialConfig::new("COM3")
        .with_baud_rate(BaudRate::B115200)
        .with_parity(Parity::Even)
        .with_flow_control(FlowControl::Hardware)
        .with_dtr(true);

    let mut stream = SerialStream::open(config)?;

    // Timeouts belong to the stream, as with `TcpStream`. A new stream has none.
    stream.set_read_timeout(Duration::from_millis(500))?;

    // ... use stream here

    Ok(())
}
```

### Line Controls

Every stream and split half has `line_controls()`, which gives you the port's settings, modem lines and breaks while it stays open. Borrow it for a quick call, or clone it to use from another thread: every copy controls the same port.

```rust,no_run
use serial_stream::{BaudRate, Result, blocking::SerialStream};
use std::time::Duration;

fn main() -> Result<()> {
    let stream = SerialStream::open("COM3")?;
    let controls = stream.line_controls();

    // Change settings without reopening, and read them back from the driver.
    controls.set_baud_rate(BaudRate::B115200)?;
    println!("Now at {} baud", controls.baud_rate()?);

    // Drive the output lines and read the inputs.
    controls.set_dtr(true)?;
    controls.set_rts(false)?;
    println!("Inputs: {:?}", controls.modem_status()?);

    // Watch for line changes from another thread with a cloned handle.
    let watcher = controls.clone();
    std::thread::spawn(move || {
        while let Ok(change) = watcher.wait_line_change(Duration::from_secs(1)) {
            println!("Lines now {:?}, break: {}", change.modem_status, change.break_received);
        }
    });

    Ok(())
}
```

A wait says "something may have changed", not what changed, so compare `modem_status` with the last one you saw. On the tokio stream, `wait_line_change` is `async` and is cancelled by dropping it.

### Half-Duplex and RS-485 (Typestate Safety)

`serial-stream` uses generic marker types to keep track of a port's direction. `FullDuplex` ports allow splitting across threads, while half-duplex ports make your program take turns: it can't read and write at the same time. Other devices on the bus can still talk over you, so your protocol needs to handle that.

You can operate in **Manual Half-Duplex** (where you manually toggle the **RTS** pin) or **Automatic Half-Duplex** (where the driver handles the toggling for **RS-485**). The typestate pattern lets you switch between the two without closing the port, and if the port has no RS-485 mode, you get your stream back with the error.

```rust,no_run
use serial_stream::{
    BaudRate, Result, SerialConfig,
    blocking::{Read, SerialStream, Write},
};

fn main() -> Result<()> {
    // Open the port in Manual Half-Duplex mode
    let config = SerialConfig::new("COM3")
        .with_baud_rate(BaudRate::B38400)
        .into_half_duplex(); // Manual mode

    let mut bus = SerialStream::open(config)?;

    // `bus.try_split()?` doesn't exist for HalfDuplex streams, so your program
    // can't start reading in the middle of a write.

    // Manually wake up a sleeping sensor by holding RTS high.
    bus.line_controls().set_rts(true)?;
    bus.write_all(b"WAKEUP_PULSE\n")?;
    bus.flush_hardware()?; // Blocks until the driver has sent everything.
    bus.line_controls().set_rts(false)?;

    // Now that the sensor is awake, hand RTS control over to the driver.
    // The port is not dropped; it moved into `AutoHalfDuplex`.
    let mut auto_bus = bus.try_into_auto()?;

    // (On Linux you can set RS-485 delays in the config beforehand.
    // Windows only supports the defaults.)
    // let auto_config = SerialConfig::new("COM3")
    //     .into_half_duplex().into_auto()
    //     .with_delay_before_send(std::time::Duration::from_millis(5));

    // `auto_bus.line_controls().set_rts(..)` is now impossible to call.
    // The Rust compiler protects you from racing the driver!

    auto_bus.write_all(b"POLL_DATA\n")?;

    let mut response = [0; 32];
    auto_bus.read(&mut response)?;

    Ok(())
}
```

### Handling Thread Interrupts and Stream Closures

The port closes automatically when you drop the stream, along with any halves and cloned `LineControls`. However, if a stream is split across threads, simply dropping the writer will not wake up a permanently blocked reader thread.

To handle graceful shutdowns in that situation, there is a `.purge()` API. It plays the role of `TcpStream::shutdown()`: it tells the driver to abort pending operations and discard buffered data, which wakes a thread blocked in a read.

```rust,no_run
use serial_stream::{
    Purge, Result,
    blocking::{BufRead, BufReader, SerialStream, Write},
};

fn main() -> Result<()> {
    let stream = SerialStream::open("COM3")?;

    let (reader, mut writer) = stream.try_split()?;

    let reader_handle = std::thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut line = String::new();

        // This will block indefinitely until data arrives OR the hardware is purged.
        match reader.read_line(&mut line) {
            Ok(_) => println!("Received: {}", line),
            Err(e) => println!("Reader safely interrupted: {}", e),
        }

        println!("Reader thread shutting down.");
    });

    writer.write_all(b"Disconnecting...\n")?;

    // Ask the driver to abort pending reads. The `.read_line()` on the reader
    // thread wakes up straight away with an `ErrorKind::ConnectionAborted` error.
    writer.purge(Purge::Read)?;

    // Wait for the reader thread to gracefully exit!
    let _ = reader_handle.join();

    Ok(())
}
```

### Async with Tokio

Enable the `tokio` feature to get `serial_stream::tokio`, which mirrors the blocking API with `AsyncRead`/`AsyncWrite` streams.

```toml
[dependencies]
serial-stream = { version = "0.1.0-alpha.8", features = ["tokio"] }
```

```rust,ignore
use serial_stream::{Result, tokio::{AsyncReadExt, AsyncWriteExt, SerialStream}};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<()> {
    let mut stream = SerialStream::open("COM3")?;

    stream.write_all(b"AT\r\n").await?;
    stream.flush().await?;

    let mut buf = [0; 64];
    let n = tokio::time::timeout(Duration::from_secs(1), stream.read(&mut buf)).await??;
    println!("Received: {:?}", &buf[..n]);

    Ok(())
}
```

Like tokio's `TcpStream`, async streams have no read or write timeouts; wrap calls in `tokio::time::timeout`. To stop a pending read, drop its future. `purge` only discards buffered data.

On Windows, a dropped async stream closes its port a moment later, once the runtime has processed the cancelled read. Reopening the same port straight away can fail with `ErrorKind::PermissionDenied`, so retry after a short sleep.

### Other Async Runtimes

The async stream is for tokio only. With smol or another runtime, use the blocking stream on its own thread:

- Split it and give each half a thread. Pass data to and from your tasks over an async channel, such as the `async-channel` crate.
- To stop a reader thread, call `purge(Purge::Read)` on the other half. The blocked read returns `ErrorKind::ConnectionAborted`.
- For an occasional call, `smol::unblock` runs it on smol's thread pool.

A stream that works on any runtime may come in a later release.

## Platform Notes

On every platform: RS-232 adapters and cables rarely carry more than about 1 Mbaud reliably. Above that, expect corrupted bytes even when the adapter accepts the speed. TTL-level adapters and short cables go further.

### Windows

- `AutoHalfDuplex` uses the driver's RTS toggle mode. Windows has no RTS delays, inverted RTS or bus termination, so setting any of them makes `open` return `ErrorKind::Unsupported`. Many USB adapters ignore RTS toggle mode entirely and handle RS-485 in their own hardware instead. FTDI's driver is one: it accepts the mode without error, but RTS doesn't follow the data. The `rs485_mode_raises_rts_while_sending` test shows whether a port really switches RTS.
- Hardware flow control drives RTS, so it can't be combined with half-duplex modes.
- On a com0com pair, writing to one end while the other end is closed waits forever. Set a write timeout (or use `tokio::time::timeout`) where that matters.
- If a USB adapter is unplugged, every call on its open stream fails with `ErrorKind::NotConnected`, and `open` fails with `ErrorKind::NotFound` until it's back. See `examples/07_reconnect.rs`.
- `flush_hardware` returns when the driver reports its buffer empty. Some USB adapters report this before the last bit has left the wire.
- Some USB adapters can't send a break. On the CH340, `set_break` sometimes succeeds without the line ever going low, and sometimes fails with OS error 31 ("A device attached to the system is not functioning"). DMX512 and LIN senders need an adapter that supports breaks.
- CH340 adapters: driver versions from 2023 onwards (3.8.x, 3.9.x) can fail to configure some chip batches, so `open` returns OS error 31 ("A device attached to the system is not functioning"). Other programs, PuTTY included, fail the same way. Installing driver 3.7.2022.1 fixes it.

### Linux

Everything above works on Linux: `available_ports` (from sysfs, with USB details), the blocking and tokio streams, line settings, DTR, RTS, break, modem status, `wait_line_change` and RS-485 mode. Android isn't supported yet.

- Your user needs to be in the `dialout` group to open serial ports: `sudo usermod -aG dialout $USER`, then log in again. Without it, `open` fails with `ErrorKind::PermissionDenied`.
- A port opens once at a time, as on Windows. A second `open` fails with `ErrorKind::PermissionDenied`, but root can still open a port that's in use.
- Changing a setting leaves DTR and RTS alone.
- `AutoHalfDuplex` uses the driver's RS-485 mode, with every setting: delays, inverted RTS and bus termination. Only some UART drivers have it, mostly on embedded boards; on a port without it, `open` and `try_into_auto` return `ErrorKind::Unsupported`, and the failed `try_into_auto` hands the stream back so you can carry on switching RTS by hand. USB adapters with an RS-485 transceiver usually switch direction in their own hardware, so open them as `FullDuplex`.
- `wait_line_change` checks the lines every 10 ms, so it reports a change up to 10 ms after it happens. USB adapter drivers count every change, so even a short pulse is reported. Built-in PC-style UARTs (`ttyS`) only count while hardware flow control is on, so without it a pulse shorter than 10 ms can be missed.
- Pseudo-terminals, such as a virtual pair made with `socat`, carry data but have no modem lines, and only do 8 data bits with no parity. Opening one with other settings fails with `ErrorKind::Unsupported`.
- Some CH340 adapters never report modem-line changes on Linux. The driver reads the lines once when the port opens, and these chips don't send updates, so `modem_status` and `wait_line_change` keep showing the levels from the open. Data, and setting DTR and RTS, still work. The same adapters report changes on Windows.

### macOS

Everything above works on macOS, with these differences:

- `available_ports` lists ports from IOKit, with USB details, as `/dev/cu.*` paths. Open those, not the matching `/dev/tty.*` nodes, which wait for carrier detect.
- macOS has no mark or space parity, so `Parity::Mark` and `Parity::Space` return `ErrorKind::Unsupported`.
- macOS has no RS-485 mode: `AutoHalfDuplex` returns `ErrorKind::Unsupported`. Switch RTS by hand with `HalfDuplex`.
- `wait_line_change` compares the line levels every 10 ms, as macOS keeps no count of changes, so a pulse shorter than that can be missed. For the same reason it never reports a break; an incoming break reads as a 0x00 byte.
- macOS applies flow control but never reports it back, so the crate remembers what you asked for, and can't tell when a driver ignores it.
- Any baud rate the driver accepts works, through Apple's own speed call.
- Closing a port waits until the driver has sent what was written, so the last bytes aren't lost. Apple's FTDI driver can be slow to report that it's done: the wait grows with the number of `write` calls, and after tens of thousands of one-byte writes, closing the port or calling `flush_hardware` took about 30 s, although every byte had already arrived. pyserial sees the same. After large writes, both take a fraction of a second, so batch small writes.
- `purge` empties macOS's own buffers, but bytes already handed to the adapter can still go out. With an FTDI adapter held back by flow control, purged bytes were sent once flow control was turned off.
- A port opens once at a time, as on Linux.
- Apple's own CH340 driver doesn't fully work with early CH340 chips (its log reports "chip version: 0x30"): the chip rejects some of the driver's requests. Data and line settings work, but modem lines never change on either end, so hardware flow control can't work either. pyserial sees the same. FTDI adapters, which macOS also has a built-in driver for, are the safer choice for line control on a Mac.

## Testing

The loopback tests need two connected ports, such as a [com0com](https://com0com.sourceforge.net/) virtual pair on Windows:

```powershell
$env:SERIAL_STREAM_TEST_PORTS = "COM10,COM11"
cargo test --features tokio
```

On Linux, use two USB adapters joined by a null-modem cable, or two serial ports in a virtual machine backed by a com0com pair on the host. For the line-control tests, use FTDI adapters rather than CH340s (see [Linux](#linux)):

```sh
export SERIAL_STREAM_TEST_PORTS=/dev/ttyUSB0,/dev/ttyUSB1
cargo test --features tokio
```

On macOS, the same with `/dev/cu.*` paths, and FTDI adapters for the line-control tests (see [macOS](#macos)).

Without the variable the loopback tests skip themselves. That is also how CI runs them: GitHub Actions builds, lints and tests on Windows, Linux and macOS for every push, with the port tests skipped.

## Examples

The [`examples`](https://github.com/fisothemes/serial-stream-rs/tree/master/examples) folder has a runnable program for each feature. Most need two ports wired to each other: two USB adapters with a null-modem cable, or a com0com virtual pair. Pass the port names as arguments:

```powershell
cargo run --example 04_purge_interrupt -- COM3 COM6
cargo run --example 11_tokio_split --features tokio -- COM3 COM6
```

On Linux and macOS, pass device paths instead, such as `-- /dev/ttyUSB0 /dev/ttyUSB1` or `-- /dev/cu.usbserial-130 /dev/cu.usbserial-140`.

For a transparent relay between two ports, the core of a serial gateway, see `14_tokio_relay`. It copies bytes both ways, mirrors DTR, RTS and breaks, and logs the traffic without slowing it (if the log falls behind, it skips some).

For messages that end in a delimiter, see `08_delimited_messages` (std's `BufReader::read_until`) and `13_tokio_codec` (tokio-util codecs). For start and end bytes with a checksum, see `15_tokio_framed_protocol`, which writes its own codec. A single `read` returns whatever has arrived, which may be part of a message or several, so framing belongs in a reader like these.

To see how fast a pair of ports goes, run `16_throughput` with `--release`. It reports the rate in large writes and in one-byte writes, as a share of the line rate.

A few tools that come in handy:

- `17_find_port` opens an adapter by its serial number or USB IDs, whatever name the OS gave it this time.
- `18_hex_monitor` prints everything a port receives in hex and as text, with timestamps, for working out an unknown protocol.
- `19_command_retry` sends commands and waits for each reply, retrying on a timeout: the shape of most device drivers.
- `20_tokio_tcp_bridge` makes a port reachable over TCP, like `ser2net`.
- `21_toml_config` loads a port's settings from a TOML file, with the `serde` feature.
