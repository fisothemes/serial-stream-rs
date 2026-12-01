//! Loopback tests need two ports wired to each other, for example a com0com
//! virtual pair on Windows. Set `SERIAL_STREAM_TEST_PORTS=COM10,COM11` to run
//! them; without it they pass without doing anything.

#![allow(dead_code)]

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Serial ports can only be opened once at a time, and `cargo test` runs tests
/// in parallel. Every test holds this lock while it uses the ports.
static PORTS: Mutex<()> = Mutex::new(());

pub fn lock_ports() -> MutexGuard<'static, ()> {
    // A failed test poisons the lock, but the ports themselves are fine.
    PORTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn port_pair() -> Option<(String, String)> {
    let ports = std::env::var("SERIAL_STREAM_TEST_PORTS").ok()?;
    let (a, b) = ports.split_once(',')?;
    Some((a.trim().to_owned(), b.trim().to_owned()))
}

/// Skips the calling test when no port pair is configured. Otherwise takes the
/// port lock for the rest of the test and returns the two port names.
#[macro_export]
macro_rules! require_ports {
    () => {
        match common::port_pair() {
            Some(pair) => (common::lock_ports(), pair),
            None => {
                eprintln!("skipped: SERIAL_STREAM_TEST_PORTS not set");
                return;
            }
        }
    };
}
