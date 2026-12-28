//! Whether this build may send at all.
//!
//! After each message libsignal-service (e4b545d, unchanged) sends the
//! account's other devices a copy, and gives in it the identity key of every
//! recipient as `destination_pni_identity_key`. The protocol has that field
//! only for recipients known by their number (a PNI). Signal for Android then
//! takes the account's id beside it for a number's, makes a new person of it
//! and shares that one with all devices, for each person written to and each
//! member of a group. Nothing here can take the field out or the person away
//! again, so without a mended library nothing is sent.
//!
//! The feature `library-mended` says that the library has been changed. It
//! comes with `agpl-signal`, and `build.rs` lets no build have it with
//! another library than the fork that has the change.

use crm_chat_network::{Error, Result};
use presage::libsignal_service::content::ContentBody;

const MENDED: bool = cfg!(feature = "library-mended");

/// Asked also before what ends in a message, as a change to a group does.
pub(crate) fn allowed() -> Result<()> {
    allowed_if(MENDED)
}

/// Only messages and edits are copied: read marks, typing and what the
/// devices tell each other still go.
pub(crate) fn allowed_for(body: &ContentBody) -> Result<()> {
    if is_copied(body) {
        allowed()
    } else {
        Ok(())
    }
}

fn is_copied(body: &ContentBody) -> bool {
    matches!(
        body,
        ContentBody::DataMessage(_) | ContentBody::EditMessage(_)
    )
}

fn allowed_if(mended: bool) -> Result<()> {
    if mended {
        return Ok(());
    }
    Err(Error::new(
        "Sending on Signal is off for now: a fault in its library would add wrong contacts on your phone",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::proto::{
        DataMessage, EditMessage, ReceiptMessage, SyncMessage, TypingMessage,
    };

    #[test]
    fn nothing_that_is_copied_goes_out_without_a_mended_library() {
        for body in [
            ContentBody::from(DataMessage::default()),
            ContentBody::EditMessage(EditMessage::default()),
        ] {
            assert!(is_copied(&body));
            assert_eq!(allowed_for(&body).is_ok(), MENDED);
        }
        for body in [
            ContentBody::from(SyncMessage::default()),
            ContentBody::from(TypingMessage::default()),
            ContentBody::from(ReceiptMessage::default()),
        ] {
            assert!(allowed_for(&body).is_ok());
        }
        assert!(allowed_if(true).is_ok() && allowed_if(false).is_err());
    }
}
