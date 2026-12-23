//! Example 21: Port Settings from a TOML File.
//! Run with: `cargo run --example 21_toml_config --features serde -- device.toml`
//!
//! This example keeps a device's serial settings in a config file, next to
//! the program's own settings, so they can change without a rebuild. The
//! first run writes a sample file to edit; later runs load it and open the
//! port.
//!
//! ```toml
//! name = "Boiler controller"
//! reply_timeout_ms = 500
//!
//! [serial]
//! port = "COM3"
//! baud_rate = 9600
//! parity = "even"
//! ```
//!
//! ## Note
//!
//! Only `port` is required in `[serial]`. Anything left out takes the same
//! default as `SerialConfig::new`: 9600 baud, 8 data bits, no parity, one stop
//! bit, no flow control, DTR and RTS high. A misspelled value, such as
//! `parity = "evn"`, fails with an error naming the setting.
//!
//! Needs the `serde` feature, plus the `toml` and `serde` crates in your own
//! project. JSON or any other serde format works the same way.
//!
//! ## PREREQUISITE
//!
//! A serial port. Pass the config file's path as the argument (default
//! `device.toml`). Run once to create the file, set `port` in it, then run
//! again.

use serde::Deserialize;
use serial_stream::blocking::SerialStream;
use serial_stream::{ErrorKind, Result, SerialConfig};
use std::fs;
use std::io;
use std::time::Duration;

/// The whole config file: the program's own settings, then the port's.
#[derive(Debug, Deserialize)]
struct DeviceConfig {
    name: String,
    reply_timeout_ms: u64,
    serial: SerialConfig<String>,
}

/// Written on the first run, for you to edit.
const SAMPLE: &str = r#"# The device this program talks to.
name = "Boiler controller"
reply_timeout_ms = 500

# Only `port` is required. Other keys: data_bits, stop_bits, flow_control,
# dtr and rts.
[serial]
port = "COM3"
baud_rate = 9600
parity = "even"
"#;

fn main() -> Result<()> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "device.toml".to_owned());

    // 1. Read the file, or write a sample one on the first run.
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            fs::write(&path, SAMPLE)?;
            println!("Wrote a sample config to {path}. Set `port` in it, then run again.");
            return Ok(());
        }
        Err(e) => return Err(e),
    };

    // 2. Parse it. A bad value fails here, naming the setting.
    let config: DeviceConfig = toml::from_str(&text)
        .map_err(|e| io::Error::new(ErrorKind::InvalidData, format!("{path}: {e}")))?;

    // 3. Open the port with the loaded settings.
    let serial = &config.serial;
    println!("{}: opening {}", config.name, serial.port());
    println!(
        "  {} baud, data bits {}, parity {}, stop bits {}, flow control {}",
        serial.baud_rate(),
        serial.data_bits(),
        serial.parity(),
        serial.stop_bits(),
        serial.flow_control()
    );
    let stream = SerialStream::open(config.serial)?;
    stream.set_read_timeout(Duration::from_millis(config.reply_timeout_ms))?;
    println!(
        "Opened. Replies time out after {} ms.",
        config.reply_timeout_ms
    );
    Ok(())
}
