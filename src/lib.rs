pub mod blocking;
#[cfg(feature = "tokio")]
pub mod tokio;

pub(crate) mod sys;

mod config;
mod purge;

pub use config::*;
pub use purge::*;
pub use std::io::{Error, ErrorKind, Result};
