//! Why something was not answered.

use std::fmt;

/// What kind of fault it is. The message says the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Words that name no period that can be worked out, such as the 30th of February.
    Unresolvable,
    /// A period outside of the years 1 to 9999.
    Overflow,
    /// A setting or an argument that cannot be.
    Value,
    /// Arguments of the tool that it cannot use. The message is for the model that sent them.
    Argument,
}

/// Why something was not answered. Words that are no date are no error: they give no match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
    message: String,
}

/// A result with the [`Error`] of this crate.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn unresolvable(message: impl Into<String>) -> Error {
        Error { kind: ErrorKind::Unresolvable, message: message.into() }
    }

    pub(crate) fn overflow(message: impl Into<String>) -> Error {
        Error { kind: ErrorKind::Overflow, message: message.into() }
    }

    pub(crate) fn value(message: impl Into<String>) -> Error {
        Error { kind: ErrorKind::Value, message: message.into() }
    }

    #[cfg(feature = "tool")]
    pub(crate) fn argument(message: impl Into<String>) -> Error {
        Error { kind: ErrorKind::Argument, message: message.into() }
    }

    /// What kind of fault it is.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// What is wrong, for people. It may change.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// There is no time zone of that name.
#[cfg(any(feature = "clock", feature = "tool"))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoZone {
    /// The one that differs by its capitals alone.
    pub near: Option<String>,
}

#[cfg(any(feature = "clock", feature = "tool"))]
impl fmt::Display for NoZone {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.near {
            Some(near) => write!(f, "there is no such time zone; the one meant may be {near:?}"),
            None => f.write_str("there is no such time zone"),
        }
    }
}

#[cfg(any(feature = "clock", feature = "tool"))]
impl std::error::Error for NoZone {}
