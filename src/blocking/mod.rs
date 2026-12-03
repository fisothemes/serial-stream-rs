//! Blocking serial ports, used like `std::net::TcpStream`.
//!
//! The common `std::io` traits are re-exported here, so one `use` line covers
//! most programs.

mod line_controls;
mod read_half;
mod stream;
mod sys;
mod write_half;

pub use line_controls::LineControls;
pub use read_half::*;
pub use std::io::{BufRead, BufReader, BufWriter, Read, Write};
pub use stream::*;
pub use write_half::*;
