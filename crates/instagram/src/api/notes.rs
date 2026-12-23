//! Notes: a line beside a person's picture for a day. As Instagram's own
//! public page code has them (2026-12-23); *unverified* here until a live
//! run says otherwise.

use serde::{Deserialize, Serialize};

use super::lenient;
use crate::meta::graphql::Operation;

pub const NOTES: Operation = Operation {
    name: "IGDInboxTrayQuery",
    doc_id: "29891721373758621",
};
pub const WRITE_NOTE: Operation = Operation {
    name: "usePolarisCreateInboxTrayItemSubmitMutation",
    doc_id: "29178303421838503",
};
pub const DELETE_NOTE: Operation = Operation {
    name: "usePolarisDeleteInboxTrayItemSubmitMutation",
    doc_id: "28419182984337833",
};

/// What the tray's items are that are notes; anything else in it is left.
pub const NOTE: &str = "note";
/// Who sees a note: those who follow this account and whom it follows.
/// The page sends the number, though its own logs say `mutual_followers`.
const MUTUAL: u8 = 0;
/// The style of a note of words only.
const WORDS: u8 = 0;

/// The web client asks for the tray with nothing set.
#[derive(Serialize)]
pub struct NotesVariables {}

#[derive(Debug, Deserialize)]
pub struct NotesData {
    #[serde(default)]
    pub response: Option<Tray>,
}

#[derive(Debug, Deserialize)]
pub struct Tray {
    #[serde(default)]
    pub inbox_tray_items: Option<Vec<Item>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub inbox_tray_item_id: Option<String>,
    #[serde(default)]
    pub inbox_tray_item_type: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub pog_info: Option<Whose>,
    #[serde(default, deserialize_with = "lenient")]
    pub note_dict: Option<Note>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Whose {
    #[serde(default)]
    pub pog_users: Option<Vec<Author>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Author {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub interop_messaging_user_fbid: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Note {
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Serialize)]
pub struct WriteVariables<'a> {
    pub input: NewItem<'a>,
}

#[derive(Serialize)]
pub struct NewItem<'a> {
    pub additional_params: NewParams<'a>,
    pub audience: u8,
    pub inbox_tray_item_type: &'a str,
}

#[derive(Serialize)]
pub struct NewParams<'a> {
    pub note_create_params: NewNote<'a>,
}

#[derive(Serialize)]
pub struct NewNote<'a> {
    /// A song's, for a note with one.
    pub note_create_info: Option<()>,
    pub note_style: u8,
    pub text: &'a str,
}

impl<'a> WriteVariables<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            input: NewItem {
                additional_params: NewParams {
                    note_create_params: NewNote {
                        note_create_info: None,
                        note_style: WORDS,
                        text,
                    },
                },
                audience: MUTUAL,
                inbox_tray_item_type: NOTE,
            },
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct WrittenData {
    #[serde(default)]
    pub xdt_create_inbox_tray_item: Option<Written>,
}

#[derive(Debug, Deserialize)]
pub struct Written {
    /// Null where Instagram did not take it.
    #[serde(default)]
    pub inbox_tray_item: Option<serde::de::IgnoredAny>,
}

#[derive(Serialize)]
pub struct DeleteVariables<'a> {
    pub inbox_tray_item_id: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct DeletedData {
    #[serde(default)]
    pub xdt_delete_inbox_tray_item: Option<Deleted>,
}

#[derive(Debug, Deserialize)]
pub struct Deleted {
    #[serde(default)]
    pub success: Option<bool>,
}
