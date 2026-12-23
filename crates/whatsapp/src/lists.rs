//! Chats sorted into lists of the account's own: the folders of the page.
//! WhatsApp keeps a list as a label, by a number it is given once, and
//! which chats have the label; both come from the phone with the rest of
//! what the account's devices share, and go back the same way. In WhatsApp
//! Business they are the shop's labels.
//!
//! WhatsApp has lists of its own among them ("Unread", "Groups"), which the
//! page shows in other ways: their numbers are kept, so that no new list
//! takes one, and nothing else ([`is_own`]).

use std::collections::BTreeSet;
use std::sync::Arc;

use crm_chat_core::{Folder, FolderRules};
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::schemas;
use whatsapp_rust::waproto::protobuf::{Message as _, MessageField};
use whatsapp_rust::waproto::whatsapp as wa;

use crate::live::chat_update;
use crate::page::{local, namespaced, Accounts};
use crate::session::{store_error, Inner};
use crate::store::Db;
use crate::{view, wa_error, Error, Update, WhatsApp};

use wa::sync_action_value::label_edit_action::ListType;
use wa::sync_action_value::LabelEditAction;

/// In the store's own facts: every list was read once.
const READ: &str = "lists";

/// WhatsApp's list of the chats with its assistant.
const ASSISTANT: &str = "__meta_ai_list__";

/// Whether the account made it, or a shop's phone did for its owner to use.
fn is_own(id: &str, label: &LabelEditAction) -> bool {
    let kind = matches!(
        label.r#type,
        None | Some(ListType::NONE | ListType::PREDEFINED | ListType::CUSTOM)
    );
    kind && id != ASSISTANT
        && label.deleted != Some(true)
        && label.is_active != Some(false)
        && label
            .name
            .as_deref()
            .is_some_and(|name| !name.trim().is_empty())
}

/// A list as stored: its folder's number, WhatsApp's own for it, and what
/// WhatsApp says of it.
struct List {
    folder: i32,
    id: String,
    label: LabelEditAction,
}

fn lists(db: &Db<'_>) -> rusqlite::Result<Vec<List>> {
    let mut found: Vec<List> = db
        .labels()?
        .into_iter()
        .filter_map(|(folder, id, body)| {
            let label = LabelEditAction::decode_from_slice(&body).ok()?;
            is_own(&id, &label).then_some(List { folder, id, label })
        })
        .collect();
    found.sort_by_key(|list| (list.label.order_index.unwrap_or(i32::MAX), list.folder));
    Ok(found)
}

fn folders(db: &Db<'_>) -> rusqlite::Result<Vec<Folder>> {
    let folder = |list: List| Folder {
        id: list.folder,
        title: list.label.name.unwrap_or_default(),
        icon: String::new(),
    };
    Ok(lists(db)?.into_iter().map(folder).collect())
}

/// The folders a chat is in.
pub(crate) fn of_chat(db: &Db<'_>, chat: &str) -> rusqlite::Result<Vec<i32>> {
    let labels = db.labels_of(chat)?;
    if labels.is_empty() {
        return Ok(Vec::new());
    }
    let mut folders: Vec<i32> = lists(db)?
        .into_iter()
        .filter(|list| labels.contains(&list.folder))
        .map(|list| list.folder)
        .collect();
    folders.sort_unstable();
    Ok(folders)
}

/// Keeps what WhatsApp says of a list; answers what the page hears.
fn keep(db: &Db<'_>, id: &str, label: &LabelEditAction) -> rusqlite::Result<Vec<Update>> {
    let before = folders(db)?;
    let folder = db.put_label(id, &label.encode_to_vec())?;
    let after = folders(db)?;
    if before == after {
        return Ok(Vec::new());
    }
    let mut updates = Vec::new();
    // Gone, or back: its chats are in one folder less, or more.
    let has = |all: &[Folder]| all.iter().any(|one| one.id == folder);
    if has(&before) != has(&after) {
        for chat in db.labelled(folder)? {
            updates.extend(chat_update(db, &chat)?);
        }
    }
    updates.push(Update::Folders { folders: after });
    Ok(updates)
}

/// Keeps that a chat is in a list, or no longer.
fn place(db: &Db<'_>, id: &str, chat: &str, inside: bool) -> rusqlite::Result<Vec<Update>> {
    db.set_labelled(id, chat, inside)?;
    Ok(chat_update(db, chat)?.into_iter().collect())
}

/// A list was made, changed or deleted on another device.
pub(crate) fn on_list(inner: &Inner, id: &str, label: &LabelEditAction) -> Result<(), Error> {
    inner.keep_lists(|db| keep(db, id, label))
}

/// A chat was put into a list on another device, or taken out.
pub(crate) fn on_place(inner: &Inner, id: &str, chat: &Jid, inside: bool) -> Result<(), Error> {
    inner.keep_lists(|db| {
        let chat = view::chat_key(db, chat)?;
        place(db, id, &chat, inside)
    })
}

/// A number no list has had, WhatsApp's own ones included.
fn next_id(db: &Db<'_>) -> rusqlite::Result<String> {
    let numbers = db.labels()?.into_iter();
    let highest = numbers
        .filter_map(|(_, id, _)| id.parse::<i64>().ok())
        .max();
    Ok((highest.unwrap_or(0).max(0) + 1).to_string())
}

impl Inner {
    fn keep_lists(
        &self,
        change: impl FnOnce(&Db<'_>) -> rusqlite::Result<Vec<Update>>,
    ) -> Result<(), Error> {
        let updates = self.store.write(change).map_err(store_error)?;
        for update in updates {
            self.emit(update);
        }
        Ok(())
    }

    /// Reads every list, once: a device linked before lists were kept heard
    /// of them long ago. They come as any change of them does.
    pub(crate) async fn read_lists(self: &Arc<Self>, client: &Client) -> Result<(), Error> {
        let known = self.store.read(|db| db.meta(READ)).map_err(store_error)?;
        if known.is_some() {
            return Ok(());
        }
        let read = client.labels().rebuild().await.map_err(wa_error)?;
        if read.is_complete() {
            self.store
                .write(|db| db.set_meta(READ, "1"))
                .map_err(store_error)?;
        }
        Ok(())
    }
}

impl WhatsApp {
    pub(crate) fn folders(&self) -> Result<Vec<Folder>, Error> {
        self.inner.store.read(folders).map_err(store_error)
    }

    fn list(&self, folder: i32) -> Result<List, Error> {
        self.inner
            .store
            .read(lists)
            .map_err(store_error)?
            .into_iter()
            .find(|list| list.folder == folder)
            .ok_or_else(|| Error::Unsupported("There is no such folder".into()))
    }

    /// Tells the account's other devices of a list, and keeps it here.
    async fn tell_list(
        &self,
        client: &Client,
        id: &str,
        label: LabelEditAction,
    ) -> Result<(), Error> {
        let mut value = wa::SyncActionValue::default();
        value.timestamp = Some(view::now() * 1000);
        value.label_edit_action = MessageField::some(label.clone());
        client
            .send_app_state_action(&schemas::LABEL_EDIT, &[id], &value)
            .await
            .map_err(wa_error)?;
        self.inner.keep_lists(|db| keep(db, id, &label))
    }

    async fn place_in_list(
        &self,
        client: &Client,
        id: &str,
        chat: &str,
        inside: bool,
    ) -> Result<(), Error> {
        let target = self.app_state_jid(client, chat).await?;
        let labels = client.labels();
        let placed = if inside {
            labels.add_chat_label(id, &target).await
        } else {
            labels.remove_chat_label(id, &target).await
        };
        placed.map_err(wa_error)?;
        self.inner.keep_lists(|db| place(db, id, chat, inside))
    }

    async fn save_list(
        &self,
        folder: Option<i32>,
        title: &str,
        chats: &[String],
    ) -> Result<i32, Error> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Unsupported("A folder needs a name".into()));
        }
        let client = self.ready_client().await?;
        let (id, label) = match folder {
            Some(folder) => {
                let list = self.list(folder)?;
                (list.id, list.label)
            }
            None => {
                // Without all of them a new one could take another's number.
                self.inner.read_lists(&client).await?;
                let (known, id) = self
                    .inner
                    .store
                    .read(|db| Ok((db.meta(READ)?.is_some(), next_id(db)?)))
                    .map_err(store_error)?;
                if !known {
                    return Err(Error::Unsupported(
                        "WhatsApp has not told of its lists yet. Try again in a minute.".into(),
                    ));
                }
                let mut label = LabelEditAction::default();
                label.color = Some(0);
                label.is_active = Some(true);
                label.r#type = Some(ListType::CUSTOM);
                (id, label)
            }
        };
        if folder.is_none() || label.name.as_deref() != Some(title) {
            let mut label = label;
            label.name = Some(title.to_owned());
            label.deleted = Some(false);
            self.tell_list(&client, &id, label).await?;
        }
        let (folder, before) = self
            .inner
            .store
            .read(|db| {
                let folder = db.label_number(&id)?.unwrap_or_default();
                Ok((folder, db.labelled(folder)?))
            })
            .map_err(store_error)?;
        let before: BTreeSet<String> = before.into_iter().collect();
        let after: BTreeSet<String> = chats.iter().cloned().collect();
        for chat in after.difference(&before) {
            self.place_in_list(&client, &id, chat, true).await?;
        }
        for chat in before.difference(&after) {
            // One that is gone from here has nothing to be taken out.
            if self.chat(chat).is_ok() {
                self.place_in_list(&client, &id, chat, false).await?;
            }
        }
        Ok(folder)
    }

    async fn delete_list(&self, folder: i32) -> Result<(), Error> {
        let list = self.list(folder)?;
        let client = self.ready_client().await?;
        client
            .labels()
            .delete_label(&list.id)
            .await
            .map_err(wa_error)?;
        let mut label = LabelEditAction::default();
        label.deleted = Some(true);
        self.inner.keep_lists(|db| {
            let updates = keep(db, &list.id, &label)?;
            for chat in db.labelled(folder)? {
                db.set_labelled(&list.id, &chat, false)?;
            }
            Ok(updates)
        })
    }

    async fn order_lists(&self, order: &[i32]) -> Result<(), Error> {
        let client = self.ready_client().await?;
        for (at, folder) in order.iter().enumerate() {
            let List { id, mut label, .. } = self.list(*folder)?;
            let at = i32::try_from(at).unwrap_or(i32::MAX);
            if label.order_index != Some(at) {
                label.order_index = Some(at);
                self.tell_list(&client, &id, label).await?;
            }
        }
        Ok(())
    }
}

impl Accounts {
    pub async fn folder_rules(&self, id: &str, folder: i32) -> Result<FolderRules, String> {
        let live = self.live(id).await?;
        let list = live.whatsapp.list(folder);
        let list = list.map_err(|error| error.to_string())?;
        let chats = live.whatsapp.inner.store.read(|db| {
            let mut chats = db.labelled(folder)?;
            chats.retain(|chat| db.chat(chat).is_ok_and(|row| row.is_some()));
            Ok(chats)
        });
        Ok(FolderRules {
            title: list.label.name.unwrap_or_default(),
            chats: chats
                .map_err(|error| store_error(error).to_string())?
                .iter()
                .map(|chat| namespaced(id, chat))
                .collect(),
            ..FolderRules::default()
        })
    }

    pub async fn save_folder(
        &self,
        id: &str,
        folder: Option<i32>,
        rules: &FolderRules,
    ) -> Result<i32, String> {
        if rules.contacts || rules.others || rules.groups || rules.channels || rules.bots {
            return Err("A WhatsApp list has chosen chats, not kinds of them".into());
        }
        let live = self.live(id).await?;
        let mut chats = Vec::new();
        for chat in &rules.chats {
            chats.push(local(id, chat)?.to_owned());
        }
        let saved = live.whatsapp.save_list(folder, &rules.title, &chats).await;
        saved.map_err(|error| error.to_string())
    }

    pub async fn delete_folder(&self, id: &str, folder: i32) -> Result<(), String> {
        let live = self.live(id).await?;
        let deleted = live.whatsapp.delete_list(folder).await;
        deleted.map_err(|error| error.to_string())
    }

    pub async fn order_folders(&self, id: &str, folders: &[i32]) -> Result<(), String> {
        let live = self.live(id).await?;
        let ordered = live.whatsapp.order_lists(folders).await;
        ordered.map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::ChatKind;

    const CHAT: &str = "15552223333@s.whatsapp.net";

    fn label(name: &str, kind: Option<ListType>) -> LabelEditAction {
        let mut label = LabelEditAction::default();
        label.name = Some(name.into());
        label.r#type = kind;
        label
    }

    #[test]
    fn a_list_is_a_folder_with_its_chats() {
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                // WhatsApp's own is not shown, but its number is taken.
                assert!(keep(db, "7", &label("Unread", Some(ListType::UNREAD)))?.is_empty());
                assert_eq!(next_id(db)?, "8");

                // The chat may be told of before its list.
                place(db, "8", CHAT, true)?;
                assert!(of_chat(db, CHAT)?.is_empty());
                let told = keep(db, "8", &label("Work", Some(ListType::CUSTOM)))?;
                assert_eq!(told.len(), 2, "the chat, and the folders");
                let known = folders(db)?;
                assert_eq!((known.len(), known[0].title.as_str()), (1, "Work"));
                assert_eq!(of_chat(db, CHAT)?, [known[0].id]);

                let mut gone = LabelEditAction::default();
                gone.deleted = Some(true);
                keep(db, "8", &gone)?;
                assert!(folders(db)?.is_empty());
                assert!(of_chat(db, CHAT)?.is_empty());
                assert_eq!(next_id(db)?, "9");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn lists_come_in_their_order() {
        Store::memory()
            .write(|db| {
                for (id, name, at) in [("1", "Last", 2), ("2", "First", 0), ("3", "Middle", 1)] {
                    let mut label = label(name, None);
                    label.order_index = Some(at);
                    keep(db, id, &label)?;
                }
                let names: Vec<_> = folders(db)?.into_iter().map(|one| one.title).collect();
                assert_eq!(names, ["First", "Middle", "Last"]);
                Ok(())
            })
            .unwrap();
    }
}
