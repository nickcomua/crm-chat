//! The stand-in's notes.

use serde_json::{json, Value};

use super::{chats, Instagram, World, ME};
use crate::api::notes as api;

fn item(pk: &str, text: &str) -> Value {
    json!({"inbox_tray_item_id": format!("note-{pk}"), "inbox_tray_item_type": "note",
        "pog_info": {"pog_users": [{"id": pk, "interop_messaging_user_fbid": chats::interop(pk)}]},
        "note_dict": {"text": text, "note_style": 0}})
}

/// How the taking away of a note goes.
pub struct Deletion {
    /// The note is gone after it.
    pub goes: bool,
    /// `xdt_delete_inbox_tray_item` of the answer.
    pub says: Value,
}

impl Instagram {
    /// From now on taking a note away goes like this.
    pub fn note_deletion(&self, goes: bool, says: Value) {
        self.world().note_deletion = Some(Deletion { goes, says });
    }

    /// Someone writes a note.
    pub fn note(&self, pk: &str, text: &str) {
        self.world().notes.insert(pk.to_owned(), text.to_owned());
    }
}

impl World {
    /// What a call of `api::notes` answers; `None` for any other.
    pub(super) fn note_call(&mut self, name: &str, variables: &Value) -> Option<Value> {
        if name == api::NOTES.name {
            // Not everything in the tray is a note.
            let other = json!({"inbox_tray_item_id": "x", "inbox_tray_item_type": "suggestion",
                "pog_info": null, "note_dict": null});
            let notes = self.notes.iter().map(|(pk, text)| item(pk, text));
            let items: Vec<Value> = std::iter::once(other).chain(notes).collect();
            return Some(json!({"response": {"inbox_tray_items": items}}));
        }
        if name == api::WRITE_NOTE.name {
            let note = &variables["input"]["additional_params"]["note_create_params"];
            let text = note["text"].as_str().unwrap_or_default();
            self.notes.insert(ME.to_owned(), text.to_owned());
            return Some(
                json!({"xdt_create_inbox_tray_item": {"inbox_tray_item": item(ME, text)}}),
            );
        }
        if name == api::DELETE_NOTE.name {
            let gone = variables["inbox_tray_item_id"].as_str().unwrap_or_default();
            let gone = gone.trim_start_matches("note-");
            if let Some(Deletion { goes, says }) = &self.note_deletion {
                if *goes {
                    self.notes.remove(gone);
                }
                return Some(json!({"xdt_delete_inbox_tray_item": says}));
            }
            let success = self.notes.remove(gone).is_some();
            return Some(json!({"xdt_delete_inbox_tray_item": {"success": success}}));
        }
        None
    }
}
