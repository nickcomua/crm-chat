//! Notes: what somebody says of today in a line, and this account's own.

use std::time::Duration;

use super::{local, lock, shown, Accounts, Live};
use crate::model::{ChatKind, User};
use crate::notes::Note;

/// How long the notes read are good for. One answer has everybody's.
pub(super) const GOOD_FOR: Duration = Duration::from_secs(5 * 60);

/// As many characters as the web client's own field takes.
const LONGEST: usize = 80;

/// Whether this person wrote it, by either of their ids: a chat's row may
/// lack the one messages know them by, and so may a note.
fn is_by(note: &Note, person: &User) -> bool {
    let [user, interop] = &note.by;
    (!person.id.is_empty() && *user == person.id)
        || (!person.interop.is_empty() && *interop == person.interop)
}

#[cfg(test)]
#[test]
fn a_notes_author_is_known_by_either_id() {
    let note = |user: &str, interop: &str| Note {
        id: "1".into(),
        by: [user.into(), interop.into()],
        text: "By the sea".into(),
    };
    let person = |id: &str, interop: &str| User {
        id: id.into(),
        interop: interop.into(),
        ..User::default()
    };
    assert!(is_by(&note("5", "85"), &person("5", "")));
    assert!(is_by(&note("5", ""), &person("5", "85")));
    assert!(is_by(&note("5", "85"), &person("", "85")));
    assert!(!is_by(&note("5", ""), &person("6", "")));
}

impl Live {
    async fn all_notes(&self) -> Result<Vec<Note>, String> {
        if let Some(notes) = self.notes.get("") {
            return Ok(notes);
        }
        let notes = self.client()?.notes().await.map_err(shown)?;
        self.notes.keep("", notes.clone());
        Ok(notes)
    }

    fn own<'a>(&self, notes: &'a [Note]) -> Option<&'a Note> {
        let me = lock(&self.overview).user_id.clone();
        notes.iter().find(|note| note.by[0] == me)
    }
}

impl Accounts {
    /// The note of a private chat's person; "" for none.
    pub async fn note_of(&self, id: &str, chat_id: &str) -> Result<String, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let person = {
            let overview = lock(&live.overview);
            let mut chats = overview.chats.iter();
            let row = chats.find(|row| row.id == chat && row.kind != ChatKind::Group);
            row.and_then(|row| row.members.first().cloned())
        };
        let Some(person) = person else {
            return Ok(String::new());
        };
        let notes = live.all_notes().await?;
        let theirs = notes.into_iter().find(|note| is_by(note, &person));
        Ok(theirs.map(|note| note.text).unwrap_or_default())
    }

    /// This account's own note; "" for none.
    pub async fn own_note(&self, id: &str) -> Result<String, String> {
        let live = self.live(id).await?;
        let notes = live.all_notes().await?;
        Ok(live
            .own(&notes)
            .map(|note| note.text.clone())
            .unwrap_or_default())
    }

    /// Writes it, for those who follow each other with this account; ""
    /// takes it away.
    pub async fn set_own_note(&self, id: &str, text: &str) -> Result<(), String> {
        let (live, text) = (self.live(id).await?, text.trim());
        if text.chars().count() > LONGEST {
            return Err(format!("A note has at most {LONGEST} characters"));
        }
        let client = live.client()?;
        if text.is_empty() {
            // Its id is of the note as it is now, not as it was read.
            live.notes.forget("");
            let notes = live.all_notes().await?;
            if let Some(own) = live.own(&notes) {
                client.delete_note(&own.id).await.map_err(shown)?;
            }
        } else {
            client.write_note(text).await.map_err(shown)?;
        }
        live.notes.forget("");
        Ok(())
    }
}
