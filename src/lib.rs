#![doc = include_str!("../README.md")]

mod board;
mod device;
mod error;
pub mod guard;
mod level;

pub use board::{LedWiz, Packet, Transport};
pub use device::{Device, Usb, find};
pub use error::{Error, Result};
pub use level::Level;

/// How many outputs an LED-Wiz has. They are numbered from 1.
pub const OUTPUTS: usize = 32;
