//! Unix backend. Not written yet: every entry point reports `Unsupported`.

use std::io;

pub(crate) fn available_ports() -> io::Result<Vec<crate::PortInfo>> {
    Err(unsupported())
}

pub(crate) fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "serial-stream: the Unix backend is not implemented yet",
    )
}
