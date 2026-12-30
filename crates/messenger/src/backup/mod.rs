//! Old encrypted chats, from Messenger's encrypted backup.
//!
//! Meta keeps a copy of a person's encrypted chats that only they can open:
//! with a PIN (it is checked by a vault of hardware security modules, which
//! then hands out the backup's recovery code) or with that 40-character
//! recovery code itself. This module opens the backup, adds this client to
//! it as one more device, and reads old messages into the history this
//! device keeps (`e2ee/history.rs`).
//!
//! ```text
//! PIN ──opaque.rs, vault.rs──▶ recovery code ──epochs.rs──▶ epoch keys
//!   ──enrol.rs──▶ a backup device ──archive.rs, minos.rs──▶ old messages
//! ```
//!
//! # Not proven yet
//!
//! Nothing here has spoken to Meta: it is tested against a stand-in server
//! only, and [`LIVE`] keeps every request from leaving. The shapes of the
//! requests come from Meta's published papers and web client and from other
//! clients that do this ("uncertain" in the docs below marks what could not
//! be confirmed in two of them).
//!
//! # Rules
//!
//! - One press is one attempt: nothing here is sent twice, whatever becomes
//!   of the answer. The vault counts an attempt when the login's first
//!   message reaches it, so even a right PIN can cost one.
//! - The PIN is not sent when [`KEEP_ATTEMPTS`] or fewer attempts are left,
//!   or when Messenger does not say how many.
//! - Nothing in the account is changed except that one device is added to
//!   the backup: no PIN, recovery method or setting is written, and no
//!   message is uploaded.
//! - The PIN and the recovery code are neither kept nor logged, and are
//!   wiped from memory after use.

mod archive;
mod crypto;
mod enrol;
mod epochs;
mod minos;
mod opaque;
mod requests;
mod restore;
mod secret;
mod state;
#[cfg(test)]
mod tests;
mod vault;

pub(crate) use requests::Service;
pub(crate) use restore::{ready_device, Backup};
pub use restore::{Method, Standing, Status};
pub use secret::Secret;

/// Leaves a made-up restored device in `dir`.
#[cfg(test)]
pub(crate) fn made_up_device(dir: &std::path::Path) {
    let pair = crate::e2ee::store::StoredKeyPair::generate;
    let device = state::Device {
        id: "6000".into(),
        backup_id: "3000".into(),
        device_key: pair(),
        storage_key: pair(),
        auth_key: pair(),
        mailbox_root_key: vec![1; 32],
        ocmf_client_state: vec![1; 32],
        epochs: std::collections::BTreeMap::new(),
    };
    let saved = state::Saved {
        device,
        pending: None,
    };
    saved.save(dir).expect("saves");
}

/// **The switch.** While this is `false`, no build contacts the backup
/// service: every request stops in `requests.rs`, the app offers no
/// "Restore earlier messages", and the CLI's `backup` commands refuse.
///
/// Turning it on needs the account owner's agreement first: a restore adds
/// a device to their backup, and looking a backup up may end their session.
pub const LIVE: bool = false;

/// A PIN is not sent when this many attempts, or fewer, are left. At none
/// the vault forgets the recovery code for good.
pub const KEEP_ATTEMPTS: u32 = 3;

/// Why old messages did not come, as the person reads it. Nothing from
/// outside is in the text: no id, no server's answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupError {
    #[error("Restoring earlier messages is not available in this version.")]
    Off,
    #[error("A restore is already running.")]
    Busy,
    #[error("Messenger has no backup of this account's encrypted chats.")]
    NoBackup,
    #[error("This backup has no PIN. Use the recovery code instead.")]
    NoPin,
    #[error("The PIN is 6 digits. Nothing was sent.")]
    PinShape,
    #[error("The recovery code is 40 letters and digits. Nothing was sent.")]
    CodeShape,
    #[error("Messenger did not say how many PIN attempts are left, so the PIN was not sent. Use the recovery code instead.")]
    AttemptsUnknown,
    #[error("Only {0} PIN attempts are left, so the PIN was not sent. Use the recovery code, or reset the PIN in Messenger on a phone that has these chats.")]
    FewAttempts(u32),
    #[error("{}", wrong_pin(*.0))]
    WrongPin(Option<u32>),
    #[error("Messenger's PIN check could not be verified, so the PIN was not sent.")]
    VaultUnverified,
    #[error("Messenger's answer to the PIN could not be verified, so the restore stopped. It may have used one PIN attempt. Nothing was tried again.")]
    AnswerUnverified,
    #[error(
        "The PIN check did not finish. It may have used one PIN attempt. Nothing was tried again."
    )]
    PinInterrupted,
    #[error("Messenger did not accept this recovery code.")]
    CodeRefused,
    #[error("The backup could not be opened with this recovery code.")]
    CodeDoesNotOpen,
    #[error("Messenger refused to add this device to the backup.")]
    DeviceRefused,
    #[error("Adding this device to the backup did not finish. Choose \"Finish\" to try once more: the PIN or code is not needed again.")]
    Unfinished,
    #[error("There is no unfinished restore. Start again.")]
    NothingToFinish,
    #[error("The backup this device was added to is gone. Restore again.")]
    Gone,
    #[error("Facebook did not accept the login. Log in again.")]
    LoggedOut,
    #[error("Messenger could not be reached. Try again later.")]
    Network,
    #[error("Messenger answered in a way this app does not understand.")]
    Answer,
    #[error("Messenger refused the request.")]
    Refused,
    #[error("This device could not keep the backup's keys.")]
    Storage,
}

fn wrong_pin(left: Option<u32>) -> String {
    match left {
        Some(1) => "That PIN is wrong. 1 attempt is left.".to_owned(),
        Some(left) => format!("That PIN is wrong. {left} attempts are left."),
        None => "That PIN is wrong. It used one attempt.".to_owned(),
    }
}

impl From<BackupError> for crate::Error {
    fn from(error: BackupError) -> Self {
        let text = error.to_string();
        match error {
            BackupError::LoggedOut => Self::LoggedOut(text),
            BackupError::Network | BackupError::PinInterrupted | BackupError::Unfinished => {
                Self::Http(text)
            }
            BackupError::Storage => Self::Io(text),
            _ => Self::Protocol(text),
        }
    }
}
