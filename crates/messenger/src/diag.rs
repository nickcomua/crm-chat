//! What went wrong, in words that may leave the crate: a line for the app's
//! log, and a sentence for the person. `Error`'s own text may carry account
//! ids, addresses or a server's answer, so it goes to neither.

use crate::Error;

/// A line for the app's log (logcat on Android, stderr on the desktop).
/// Steps, kinds of errors and counts only: never cookies, ids, names or
/// contents. The shell has no `tracing` subscriber, so a `tracing` line is
/// seen in the examples only.
macro_rules! diag {
    ($($arg:tt)*) => {
        eprintln!("crm-chat: messenger: {}", format_args!($($arg)*))
    };
}
pub(crate) use diag;

/// Errors whose whole text this crate writes itself, by how they start.
const WHOLE: &[&str] = &[
    "the messages page has no ",
    "facebook.com shows the login page",
    "facebook.com asks ",
    "the gateway closed before the mailbox synced",
    "the gateway is draining",
    "the gateway refused the login",
    "the mailbox did not sync in ",
    "no answer to the ",
    "the encrypted-chat login failed ",
    "MAWCatQuery returned no token",
    "no c_user cookie",
    "no xs cookie",
    "no saved login",
    "push registration ",
];

/// Errors that go on with something from outside: only this much is said.
const START: &[&str] = &[
    "could not connect",
    "timed out",
    "the request failed",
    "the answer was cut short",
    "the cookies belong to another account",
    "gateway",
    "lightspeed program",
    "device registration answered",
    "device registration failed",
    "MAWCatQuery",
    "encrypted-chat socket",
    "the encrypted-chat socket closed",
    "unexpected answer to the login",
    "noise",
    "signal",
];

impl Error {
    /// The error's kind, and what failed where that is this crate's own
    /// wording: safe to log and to show.
    pub fn reason(&self) -> String {
        let (kind, text) = match self {
            // Never the page's address, which may say whose it is.
            Self::Checkpoint(_) => return "checkpoint".to_owned(),
            Self::Status { .. } | Self::Refused(_) => return self.to_string(),
            Self::Session(text) => ("session", text),
            Self::LoggedOut(text) => ("logged out", text),
            Self::Http(text) => ("http", text),
            Self::Protocol(text) => ("protocol", text),
            Self::Io(text) => ("io", text),
        };
        if WHOLE.iter().any(|start| text.starts_with(start)) {
            return format!("{kind}: {text}");
        }
        match START.iter().find(|start| text.starts_with(**start)) {
            Some(start) => format!("{kind}: {start}"),
            None => kind.to_owned(),
        }
    }

    /// Facebook itself said this, rather than nobody or this device.
    pub(crate) fn answered(&self) -> bool {
        match self {
            Self::LoggedOut(_)
            | Self::Protocol(_)
            | Self::Status { .. }
            | Self::Checkpoint(_)
            | Self::Refused(_) => true,
            Self::Session(_) | Self::Http(_) | Self::Io(_) => false,
        }
    }

    /// Why Messenger did not open, for the person.
    pub(crate) fn for_person(&self) -> String {
        let what = match self {
            Self::Refused(why) => return (*why).to_owned(),
            Self::Session(_) | Self::LoggedOut(_) => "Facebook did not accept the login",
            Self::Http(_) => "Messenger could not be reached",
            Self::Status { .. } => "Messenger answered with an error",
            Self::Checkpoint(_) => "Facebook asks for something on its own page first",
            Self::Protocol(_) => "Messenger answered in a way this app does not understand",
            Self::Io(_) => "This device could not keep the Messenger account",
        };
        format!("{what} ({}).", self.reason())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_says_what_failed_and_nothing_from_outside() {
        let whole = Error::Protocol("the messages page has no Lightspeed version".into());
        assert_eq!(
            whole.reason(),
            "protocol: the messages page has no Lightspeed version"
        );
        for error in [
            Error::Http("could not connect: https://www.facebook.com/?id=100099: refused".into()),
            Error::LoggedOut("the cookies belong to another account: 100099, not 1".into()),
            Error::Protocol("device registration failed: status 400, 100099".into()),
            Error::Protocol("{\"secret\": 100099}".into()),
            Error::Checkpoint("https://www.facebook.com/checkpoint/100099/".into()),
            Error::Io("/data/100099/session.json: denied".into()),
        ] {
            for text in [error.reason(), error.for_person()] {
                assert!(!text.contains("100099"), "{text}");
                assert!(!text.contains("facebook.com/"), "{text}");
            }
        }
    }
}
