//! The Lightspeed stored procedures this client reads, typed.
//!
//! Argument positions come from the web client's own procedure modules
//! (`LSUpsertMessage`, `LSDeleteThenInsertThread`, …), which copy each
//! positional argument into a named column: `{text:e[0], threadKey:e[3]}`.

use super::program::{Args, Call};

/// A chat as the mailbox has it (`deleteThenInsertThread`), or an encrypted
/// one as its metadata has it (`updateOrInsertThread`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Thread {
    pub thread_key: i64,
    /// 1 one-to-one, 2 group, 15 encrypted one-to-one, 16 encrypted group,
    /// others for pages, communities, …
    pub thread_type: i64,
    pub name: Option<String>,
    pub snippet: Option<String>,
    /// The snippet is Messenger's own line. Only a hint: which chats are
    /// worth a look ([`crate::mailbox::Mailbox::talk`]).
    pub snippet_is_admin: bool,
    pub snippet_sender: Option<i64>,
    pub picture_url: Option<String>,
    pub last_activity_ms: i64,
    pub last_read_ms: i64,
    pub folder: Option<String>,
    pub mute_expire_ms: i64,
    pub parent_thread_key: i64,
    pub member_count: Option<i64>,
    pub unread_count: Option<i64>,
    pub cannot_reply_reason: Option<String>,
}

impl Thread {
    /// An encrypted dialog, in the encrypted chats' metadata.
    pub const ENCRYPTED_DIALOG: i64 = 15;
    /// An encrypted group.
    pub const ENCRYPTED_GROUP: i64 = 16;

    /// Whether its messages go over the encrypted-chat socket: this row only
    /// says that the chat exists.
    pub fn is_encrypted(&self) -> bool {
        matches!(
            self.thread_type,
            Self::ENCRYPTED_DIALOG | Self::ENCRYPTED_GROUP
        )
    }
}

/// A person (`deleteThenInsertContact`, `verifyContactRowExists`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Contact {
    pub id: i64,
    pub name: Option<String>,
    pub first_name: Option<String>,
    pub picture_url: Option<String>,
    pub username: Option<String>,
}

/// A message (`upsertMessage`, `insertMessage`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MessageRow {
    pub thread_key: i64,
    pub message_id: String,
    pub offline_threading_id: Option<String>,
    pub timestamp_ms: i64,
    pub sender_id: i64,
    pub text: Option<String>,
    pub sticker_id: Option<i64>,
    pub is_admin_message: bool,
    pub is_unsent: bool,
    pub reply_source_id: Option<String>,
    pub reply_snippet: Option<String>,
    pub reply_text: Option<String>,
    pub reply_to_user_id: Option<i64>,
    pub is_forwarded: bool,
    pub edit_count: i64,
}

/// What kind of file an attachment row describes. Messenger's
/// `attachmentType`: 1 sticker, 2 photo, 3 animated image, 4 video,
/// 5 audio, 6 file, 7 XMA (link card).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttachmentType {
    Sticker,
    Photo,
    Animated,
    Video,
    Audio,
    File,
    #[default]
    Other,
}

impl AttachmentType {
    fn from_code(code: Option<i64>) -> Self {
        match code {
            Some(1) => Self::Sticker,
            Some(2) => Self::Photo,
            Some(3) => Self::Animated,
            Some(4) => Self::Video,
            Some(5) => Self::Audio,
            Some(6) => Self::File,
            _ => Self::Other,
        }
    }
}

/// A file on a message (`insertBlobAttachment`, `insertAttachment`,
/// `insertStickerAttachment`, `insertXmaAttachment`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Attachment {
    pub thread_key: i64,
    pub message_id: String,
    pub attachment_fbid: Option<String>,
    pub kind: AttachmentType,
    pub filename: Option<String>,
    pub filesize: Option<i64>,
    pub url: Option<String>,
    pub mime: Option<String>,
    pub preview_url: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration_ms: Option<i64>,
    pub title: Option<String>,
    pub index: i64,
}

/// One reaction (`upsertReaction`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReactionRow {
    pub thread_key: i64,
    pub message_id: String,
    pub actor_id: i64,
    pub reaction: String,
    pub timestamp_ms: i64,
}

/// What the program does, in this client's terms.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Thread(Thread),
    Contact(Contact),
    /// Who an encrypted thread is with on the encrypted-chat socket: the
    /// other person's id, or the group's. Its thread key is another number.
    EncryptedChat {
        thread_key: i64,
        chat: i64,
    },
    Participant {
        thread_key: i64,
        contact_id: i64,
    },
    /// Someone left a group, or was taken out of it.
    ParticipantGone {
        thread_key: i64,
        contact_id: i64,
    },
    Message(MessageRow),
    Attachment(Attachment),
    Reaction(ReactionRow),
    ReactionRemoved {
        thread_key: i64,
        message_id: String,
        actor_id: i64,
    },
    MessageDeleted {
        thread_key: i64,
        message_id: String,
    },
    MessageEdited {
        message_id: String,
        text: String,
        edit_count: i64,
    },
    /// Someone in the thread read up to a time.
    ReadReceipt {
        thread_key: i64,
        contact_id: i64,
        watermark_ms: i64,
    },
    /// Someone in the thread types, or stopped.
    Typing {
        thread_key: i64,
        contact_id: i64,
        typing: bool,
    },
    /// This account read the thread up to a time (on any device).
    ThreadRead {
        thread_key: i64,
        watermark_ms: i64,
    },
    /// A sync transaction's start: the database's new cursor.
    SyncCursor {
        database: i64,
        cursor: String,
    },
    /// A range of the thread's history is present; `has_more_before` says
    /// whether older messages exist.
    MessageRange {
        thread_key: i64,
        has_more_before: bool,
    },
}

/// The rows of the calls this client understands, in order.
pub fn rows(calls: &[Call]) -> Vec<Row> {
    calls.iter().filter_map(row).collect()
}

fn row(call: &Call) -> Option<Row> {
    let a = Args(&call.args);
    Some(match call.name.as_str() {
        "deleteThenInsertThread" => Row::Thread(Thread {
            thread_key: a.i64(7)?,
            thread_type: a.i64(9).unwrap_or(0),
            name: a.text(3),
            snippet: a.text(2),
            snippet_is_admin: a.bool(17),
            snippet_sender: a.i64(18),
            picture_url: a.text(4),
            last_activity_ms: a.i64(0).unwrap_or(0),
            last_read_ms: a.i64(1).unwrap_or(0),
            folder: a.text(10),
            mute_expire_ms: a.i64(14).unwrap_or(0),
            parent_thread_key: a.i64(35).unwrap_or(0),
            member_count: a.i64(77),
            unread_count: a.i64(89),
            cannot_reply_reason: a.text(30),
        }),
        // The same columns up to the 20th; the later ones differ.
        "updateOrInsertThread" => Row::Thread(Thread {
            thread_key: a.i64(7)?,
            thread_type: a.i64(9).unwrap_or(0),
            name: a.text(3),
            snippet: a.text(2),
            snippet_is_admin: a.bool(17),
            snippet_sender: a.i64(18),
            picture_url: a.text(4),
            last_activity_ms: a.i64(0).unwrap_or(0),
            last_read_ms: a.i64(1).unwrap_or(0),
            folder: a.text(10),
            mute_expire_ms: a.i64(14).unwrap_or(0),
            ..Thread::default()
        }),
        "verifyHybridThreadExists" => Row::EncryptedChat {
            thread_key: a.i64(0)?,
            chat: a.i64(1)?,
        },
        "updateThreadAuthorityAndMappingWithOTIDFromJID" => Row::EncryptedChat {
            chat: a.i64(0)?,
            thread_key: a.i64(1)?,
        },
        "deleteThenInsertContact" => Row::Contact(Contact {
            id: a.i64(0)?,
            name: a.text(9),
            first_name: a.text(18),
            picture_url: a.text(2),
            username: a.text(43),
        }),
        "verifyContactRowExists" => Row::Contact(Contact {
            id: a.i64(0)?,
            name: a.text(3),
            first_name: a.text(21),
            picture_url: a.text(2),
            username: None,
        }),
        "addParticipantIdToGroupThread" => Row::Participant {
            thread_key: a.i64(0)?,
            contact_id: a.i64(1)?,
        },
        "removeParticipantFromThread" => Row::ParticipantGone {
            thread_key: a.i64(0)?,
            contact_id: a.i64(1)?,
        },
        "upsertMessage" | "insertMessage" => Row::Message(MessageRow {
            text: a.str(0),
            thread_key: a.i64(3)?,
            timestamp_ms: a.i64(5).unwrap_or(0),
            message_id: a.str(8)?,
            offline_threading_id: a.str(9),
            sender_id: a.i64(10).unwrap_or(0),
            sticker_id: a.i64(11),
            is_admin_message: a.bool(12),
            is_unsent: a.bool(17),
            reply_source_id: a.text(23),
            reply_snippet: a.text(27),
            reply_text: a.text(28),
            reply_to_user_id: a.i64(29),
            is_forwarded: a.bool(43),
            edit_count: a.i64(68).unwrap_or(0),
        }),
        "insertBlobAttachment" => Row::Attachment(Attachment {
            filename: a.text(0),
            filesize: a.i64(1),
            url: a.text(3),
            mime: a.text(6),
            preview_url: a.text(8),
            width: a.i64(14),
            height: a.i64(15),
            duration_ms: a.i64(22),
            index: a.i64(23).unwrap_or(0),
            thread_key: a.i64(27)?,
            kind: AttachmentType::from_code(a.i64(29)),
            message_id: a.str(32)?,
            attachment_fbid: a.str(34),
            title: a.text(38),
        }),
        "insertAttachment" => Row::Attachment(Attachment {
            filename: a.text(1),
            filesize: a.i64(2),
            url: a.text(5),
            mime: a.text(8),
            preview_url: a.text(10),
            width: a.i64(16),
            height: a.i64(17),
            duration_ms: a.i64(25),
            index: a.i64(26).unwrap_or(0),
            thread_key: a.i64(32)?,
            kind: AttachmentType::from_code(a.i64(34)),
            message_id: a.str(37)?,
            attachment_fbid: a.str(39),
            title: a.text(66),
        }),
        "insertStickerAttachment" => Row::Attachment(Attachment {
            url: a.text(0),
            mime: a.text(3),
            preview_url: a.text(4),
            width: a.i64(9),
            height: a.i64(10),
            index: a.i64(12).unwrap_or(0),
            thread_key: a.i64(14)?,
            message_id: a.str(18)?,
            attachment_fbid: a.str(19),
            kind: AttachmentType::Sticker,
            ..Attachment::default()
        }),
        "insertXmaAttachment" => Row::Attachment(Attachment {
            filename: a.text(1),
            url: a.text(4),
            mime: a.text(7),
            preview_url: a.text(8),
            width: a.i64(13),
            height: a.i64(14),
            index: a.i64(20).unwrap_or(0),
            thread_key: a.i64(25)?,
            message_id: a.str(30)?,
            attachment_fbid: a.str(32),
            title: a.text(58),
            kind: AttachmentType::Other,
            ..Attachment::default()
        }),
        "upsertReaction" => Row::Reaction(ReactionRow {
            thread_key: a.i64(0)?,
            timestamp_ms: a.i64(1).unwrap_or(0),
            message_id: a.str(2)?,
            actor_id: a.i64(3)?,
            reaction: a.str(4)?,
        }),
        "deleteReaction" => Row::ReactionRemoved {
            thread_key: a.i64(0)?,
            message_id: a.str(1)?,
            actor_id: a.i64(2)?,
        },
        "deleteMessage" => Row::MessageDeleted {
            thread_key: a.i64(0)?,
            message_id: a.str(1)?,
        },
        "editMessage" => Row::MessageEdited {
            message_id: a.str(0)?,
            text: a.str(2).unwrap_or_default(),
            edit_count: a.i64(3).unwrap_or(0),
        },
        "updateReadReceipt" => Row::ReadReceipt {
            watermark_ms: a.i64(0)?,
            thread_key: a.i64(1)?,
            contact_id: a.i64(2)?,
        },
        "updateTypingIndicator" => Row::Typing {
            thread_key: a.i64(0)?,
            contact_id: a.i64(1)?,
            typing: a.bool(2),
        },
        "markThreadRead" | "markThreadReadV2" => Row::ThreadRead {
            watermark_ms: a.i64(0)?,
            thread_key: a.i64(1)?,
        },
        "executeFirstBlockForSyncTransaction" | "executeFirstBlockForSyncTransactionV4" => {
            Row::SyncCursor {
                database: a.i64(0)?,
                cursor: a.text(3).filter(|c| c != "dummy_cursor")?,
            }
        }
        "insertNewMessageRange" | "updateExistingMessageRange" => Row::MessageRange {
            thread_key: a.i64(0)?,
            has_more_before: a.bool(7),
        },
        other => {
            tracing::debug!(call = other, "lightspeed: not read");
            return None;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ls::program::parse;

    fn args(len: usize, set: &[(usize, &str)]) -> String {
        let mut out = vec!["[9]".to_owned(); len];
        for (index, value) in set {
            out[*index] = (*value).to_owned();
        }
        out.join(",")
    }

    /// Calls shaped like the server's (argument positions from the web
    /// client's procedures), with made-up values.
    #[test]
    fn reads_threads_messages_and_reactions() {
        let thread = args(
            90,
            &[
                (0, r#"[19,"1700000000000"]"#),
                (2, r#""hi""#),
                (3, r#""Group name""#),
                (7, r#"[19,"42"]"#),
                (9, r#"[19,"2"]"#),
                (10, r#""inbox""#),
            ],
        );
        let message = args(
            70,
            &[
                (0, r#""hello""#),
                (3, r#"[19,"42"]"#),
                (5, r#"[19,"1700000000001"]"#),
                (8, r#""mid.$a""#),
                (10, r#"[19,"7"]"#),
                (23, r#""mid.$b""#),
            ],
        );
        let program = format!(
            r#"{{"name":null,"step":[1,[5,"deleteThenInsertThread",{thread}],[5,"upsertMessage",{message}],[5,"upsertReaction",[19,"42"],[19,"1"],"mid.$a",[19,"7"],"👍"],[5,"executeFirstBlockForSyncTransactionV4",[19,"1"],[19,"5"],[9],"CURSOR"]]}}"#
        );
        let rows = rows(&parse(&program).unwrap());
        let Row::Thread(t) = &rows[0] else {
            panic!("{rows:?}")
        };
        assert_eq!(
            (t.thread_key, t.thread_type, t.name.as_deref()),
            (42, 2, Some("Group name"))
        );
        let Row::Message(m) = &rows[1] else {
            panic!("{rows:?}")
        };
        assert_eq!(m.text.as_deref(), Some("hello"));
        assert_eq!(m.sender_id, 7);
        assert_eq!(m.reply_source_id.as_deref(), Some("mid.$b"));
        assert!(matches!(&rows[2], Row::Reaction(r) if r.reaction == "👍" && r.actor_id == 7));
        assert_eq!(
            rows[3],
            Row::SyncCursor {
                database: 1,
                cursor: "CURSOR".into()
            }
        );
    }
}
