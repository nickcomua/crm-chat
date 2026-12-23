//! Notes: what somebody says of today in a line, and this account's own.

use std::time::Duration;

use super::{local, lock, shown, Accounts, Live};
use crate::notes::Note;

/// How long the notes read are good for. One answer has everybody's.
pub(super) const GOOD_FOR: Duration = Duration::from_secs(5 * 60);

/// As many characters as the web client's own field takes.
const LONGEST: usize = 80;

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
        let Some(person) = live.person_in(local(id, chat_id)?) else {
            return Ok(String::new());
        };
        let notes = live.all_notes().await?;
        let mut theirs = notes.into_iter().filter(|note| note.by.contains(&person));
        Ok(theirs.next().map(|note| note.text).unwrap_or_default())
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
