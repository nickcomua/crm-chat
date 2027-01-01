//! Notes (`api::notes` names the calls).

use std::time::Duration;

use crate::api::notes as api;
use crate::{Client, Error};

/// How long a note that was taken away may still be listed.
const STILL_LISTED: Duration = Duration::from_secs(2);

/// Somebody's note of today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Note {
    pub id: String,
    /// Its author: their user id and the id messages know them by.
    pub by: [String; 2],
    pub text: String,
}

fn note(item: api::Item) -> Option<Note> {
    if item.inbox_tray_item_type.as_deref() != Some(api::NOTE) {
        return None;
    }
    let author = item.pog_info?.pog_users?.into_iter().next()?;
    Some(Note {
        id: item.inbox_tray_item_id?,
        by: [
            author.id?,
            author.interop_messaging_user_fbid.unwrap_or_default(),
        ],
        text: item.note_dict?.text.unwrap_or_default(),
    })
}

impl Client {
    /// The notes there are now, this account's own among them.
    pub(crate) async fn notes(&self) -> Result<Vec<Note>, Error> {
        let data: api::NotesData = self.graphql(api::NOTES, &api::NotesVariables {}).await?;
        let tray = data.response.and_then(|tray| tray.inbox_tray_items);
        let tray = tray.ok_or_else(|| Error::Protocol("Instagram sent no notes".into()))?;
        Ok(tray.into_iter().filter_map(note).collect())
    }

    /// Writes this account's note, in place of the one it has.
    pub(crate) async fn write_note(&self, text: &str) -> Result<(), Error> {
        let asked = api::WriteVariables::new(text);
        let data: api::WrittenData = self.graphql(api::WRITE_NOTE, &asked).await?;
        let written = data.xdt_create_inbox_tray_item;
        match written.and_then(|written| written.inbox_tray_item) {
            Some(_) => Ok(()),
            None => Err(Error::Protocol("Instagram did not take the note".into())),
        }
    }

    /// Takes a note away. The web client does not read what Instagram says
    /// of it (`success`), so where that is not a yes, the notes are read
    /// again and say whether it is gone.
    pub(crate) async fn delete_note(&self, note: &str) -> Result<(), Error> {
        let asked = api::DeleteVariables {
            inbox_tray_item_id: note,
        };
        let data: api::DeletedData = self.graphql(api::DELETE_NOTE, &asked).await?;
        let deleted = data.xdt_delete_inbox_tray_item;
        let said = deleted.map(|deleted| deleted.success);
        if said == Some(Some(true)) {
            return Ok(());
        }
        diag!("a note was taken away, and Instagram said {said:?}");
        for wait in [Duration::ZERO, STILL_LISTED] {
            tokio::time::sleep(wait).await;
            let left = self.notes().await?;
            if !left.iter().any(|left| left.id == note) {
                return Ok(());
            }
        }
        Err(Error::Protocol("Instagram kept the note".into()))
    }
}
