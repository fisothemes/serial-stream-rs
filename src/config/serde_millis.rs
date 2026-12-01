//! Durations in config files as plain integer milliseconds, so a TOML file
//! says `delay_before_send_ms = 2` instead of `{ secs = 0, nanos = 2000000 }`.

use serde::{Deserialize, Deserializer, Serializer};
use std::time::Duration;

/// Rounds up, so a sub-millisecond duration doesn't save as 0.
fn to_millis(duration: Duration) -> u64 {
    duration
        .as_nanos()
        .div_ceil(1_000_000)
        .try_into()
        .unwrap_or(u64::MAX)
}

pub(crate) fn serialize<S: Serializer>(
    duration: &Duration,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_u64(to_millis(*duration))
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Duration, D::Error> {
    u64::deserialize(deserializer).map(Duration::from_millis)
}
