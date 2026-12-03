//! Placeholder until the Unix backend exists. `open` always fails, so the
//! other methods can never be reached.

use crate::Purge;
use crate::config::{Direction, SerialConfig};
use std::convert::Infallible;
use std::io;
use std::time::Duration;

#[derive(Debug, Clone)]
pub(crate) struct InnerStream(Infallible);

#[allow(clippy::unused_self)]
impl InnerStream {
    pub(crate) fn port(&self) -> crate::sys::Port<'_> {
        crate::sys::Port(&self.0)
    }

    pub(crate) fn is_unique(&self) -> bool {
        match self.0 {}
    }

    pub(crate) fn lock_line_wait(&self) -> std::sync::MutexGuard<'_, ()> {
        match self.0 {}
    }

    pub(crate) fn open<P: AsRef<str>, D: Direction>(_: &SerialConfig<P, D>) -> io::Result<Self> {
        Err(crate::sys::unsupported())
    }

    pub(crate) fn read(&self, _: &mut [u8]) -> io::Result<usize> {
        match self.0 {}
    }
    pub(crate) fn write(&self, _: &[u8]) -> io::Result<usize> {
        match self.0 {}
    }
    pub(crate) fn purge(&self, _: Purge) -> io::Result<()> {
        match self.0 {}
    }
    pub(crate) fn bytes_to_read(&self) -> io::Result<usize> {
        match self.0 {}
    }
    pub(crate) fn bytes_to_write(&self) -> io::Result<usize> {
        match self.0 {}
    }
    pub(crate) fn flush_hardware(&self) -> io::Result<()> {
        match self.0 {}
    }
    pub(crate) fn read_timeout(&self) -> Option<Duration> {
        match self.0 {}
    }
    pub(crate) fn write_timeout(&self) -> Option<Duration> {
        match self.0 {}
    }
    pub(crate) fn set_read_timeout(&self, _: Option<Duration>) -> io::Result<()> {
        match self.0 {}
    }
    pub(crate) fn set_write_timeout(&self, _: Option<Duration>) -> io::Result<()> {
        match self.0 {}
    }
}
