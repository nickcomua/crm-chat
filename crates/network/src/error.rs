//! What a network call answers when it fails.
//!
//! The page shows an error as a line of text, and the shells hand it the
//! text (`Result<T, String>` in every Tauri command today). [`Error`] is that
//! text in a type of its own: it serialises as the bare string, so a shell
//! that returns it where it returned a `String` changes nothing the page
//! sees, and `?` turns a network crate's `String` error into it, so moving
//! a network onto the trait is mechanical.
//!
//! Why a type and not `String`: the trait's signatures are shared by every
//! network, the mock and both test halves. A newtype lets kinds of failure
//! the tests or the dispatcher need to tell apart (an unknown account, a
//! logged-out one) be added later as constructors and queries, without
//! changing a single signature; going from `String` to a type later would
//! touch every implementation. Until then it is only text.

use std::fmt;

/// A failed network call: the text the page shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Error(String);

/// A network call's answer.
pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    /// An error with this text.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The text the page shows.
    pub fn text(&self) -> &str {
        &self.0
    }

    /// A capability the network does not have, for code that reaches one
    /// by name (the `peer` steps, a dispatcher).
    pub fn unsupported(capability: &str) -> Self {
        Self(format!("not on this network: {capability}"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<&str> for Error {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl From<Error> for String {
    fn from(error: Error) -> Self {
        error.0
    }
}

/// As the bare string, the JSON a shell's command answered before.
impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Error;

    fn fails() -> Result<(), String> {
        Err("no such chat".into())
    }

    fn through() -> super::Result<()> {
        fails()?;
        Ok(())
    }

    #[test]
    fn a_string_error_converts_with_question_mark() {
        assert_eq!(through(), Err(Error::new("no such chat")));
    }

    #[test]
    fn the_page_sees_the_same_string() {
        let error = Error::new("Chat not found");
        assert_eq!(
            serde_json::to_string(&error).expect("serialises"),
            serde_json::to_string("Chat not found").expect("serialises")
        );
        assert_eq!(String::from(error.clone()), "Chat not found");
        assert_eq!(error.to_string(), "Chat not found");
    }
}
