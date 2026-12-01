/// Which direction [`purge`](crate::blocking::SerialStream::purge) clears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Purge {
    /// Discard received data that hasn't been read, and abort pending reads.
    Read,
    /// Discard written data that hasn't been sent, and abort pending writes.
    Write,
    /// Both directions.
    Both,
}
