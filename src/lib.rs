#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(missing_docs)]

pub mod blocking;
#[cfg(feature = "tokio")]
#[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
pub mod tokio;

mod handle;
pub(crate) mod sys;

mod config;
mod purge;

pub use config::*;
pub use purge::*;
pub use std::io::{Error, ErrorKind, Result};
