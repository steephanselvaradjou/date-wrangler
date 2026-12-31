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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
    message: String,
}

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

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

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
