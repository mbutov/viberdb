//! One error type for the whole program: a message for the user, exit code 1.

use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    Msg(String),
    Io(io::Error),
    /// The reader has what it asked for (a page of the MCP server is full): the command stops, as on a
    /// closed pipe, and it is not a failure.
    Stopped,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn is_broken_pipe(&self) -> bool {
        matches!(self, Error::Io(e) if e.kind() == io::ErrorKind::BrokenPipe)
    }

    /// The reader stopped the command (`Stopped`) or went away (a closed pipe).
    pub fn is_stop(&self) -> bool {
        matches!(self, Error::Stopped) || self.is_broken_pipe()
    }
}

pub fn fail<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Msg(msg.into()))
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Msg(m) => f.write_str(m),
            Error::Io(e) => write!(f, "{e}"),
            Error::Stopped => f.write_str("stopped by the reader"),
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Msg(e.to_string().trim_end().to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Msg(e.to_string())
    }
}

impl From<String> for Error {
    fn from(m: String) -> Self {
        Error::Msg(m)
    }
}

/// Adds the path to an io::Error: "No such file or directory (os error 2): /x".
pub trait IoContext<T> {
    fn at(self, path: &std::path::Path) -> Result<T>;
}

impl<T> IoContext<T> for io::Result<T> {
    fn at(self, path: &std::path::Path) -> Result<T> {
        self.map_err(|e| Error::Io(io::Error::new(e.kind(), format!("{e}: {}", path.display()))))
    }
}
