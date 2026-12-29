use std::io;

/// What the functions here give.
pub type Result<T> = std::result::Result<T, Error>;

/// What can go wrong.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The USB HID devices of this computer can't be listed.
    Hid(String),
    /// There is no LED-Wiz at this path: nothing at all, or another device.
    NotLedWiz(String),
    /// The system refuses to open the board. On Linux that is often about
    /// permission, which takes a udev rule.
    Open {
        /// The path of the board.
        path: String,
        /// What the system says about it.
        reason: String,
    },
    /// Other programs have the board open, by name and process ID.
    InUse(Vec<String>),
    /// Outputs go from 1 to 32.
    NoSuchOutput(usize),
    /// A packet could not be sent. The outputs may be in any state.
    Send(io::Error),
    /// The [guard](crate::guard) process could not be started.
    GuardStart(io::Error),
    /// The [guard](crate::guard) process has ended.
    GuardGone,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hid(why) => write!(f, "can't list the USB HID devices: {why}"),
            Self::NotLedWiz(path) => write!(f, "there is no LED-Wiz at {path}"),
            Self::Open { path, reason } => write!(f, "can't open {path}: {reason}"),
            Self::InUse(users) => write!(f, "the board is in use by {}", users.join(", ")),
            Self::NoSuchOutput(output) => write!(f, "there is no output {output}, only 1 to 32"),
            Self::Send(e) => write!(f, "can't send to the board: {e}"),
            Self::GuardStart(e) => write!(f, "can't start the guard process: {e}"),
            Self::GuardGone => write!(f, "the guard process is gone"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Send(e) | Self::GuardStart(e) => Some(e),
            _ => None,
        }
    }
}
