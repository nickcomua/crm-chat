//! The folders the account's chats are sorted into, where the network keeps
//! them for all its devices, and what a person's profile leads to: the
//! groups both are in, and the account's own note on them.

use crm_chat_core as core;
use crm_chat_core::{FolderRules, NamedChat, NamedChats};
use crm_chat_network::{async_trait, EditFolders, Error, PersonNotes, Related, Result};
use serde::{Deserialize, Serialize};

use crate::accounts::{local, Accounts, Live};
use crate::model::Chat;
use crate::protocol::Protocol;

/// A folder as the client tells it ([`Hub::set_folders`](crate::Hub)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    /// The network's own id of it.
    pub key: String,
    /// With the client's ids of the chats. Unlike Telegram's, what is left
    /// out (muted, read) is left out of the chosen chats too.
    pub rules: FolderRules,
}

/// The page's number for a folder: the same after a restart.
fn number(key: &str) -> i32 {
    let hash = key.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    i32::try_from(hash >> 1).unwrap_or(1).max(1)
}

impl Folder {
    pub(crate) fn shown(&self) -> core::Folder {
        core::Folder {
            id: number(&self.key),
            title: self.rules.title.clone(),
            icon: self.rules.icon.clone(),
        }
    }

    /// Whether the chat is in it; `waits`: it has something unread.
    fn holds(&self, chat: &Chat, waits: bool) -> bool {
        let rules = &self.rules;
        let kind = if chat.group {
            rules.groups
        } else {
            rules.contacts || rules.others
        };
        (kind || rules.chats.contains(&chat.id))
            && !rules.without.contains(&chat.id)
            && !(rules.no_muted && chat.muted)
            && !(rules.no_read && !waits)
            && !(rules.no_archived && chat.archived)
    }
}

/// The page's numbers of the folders a chat is in.
pub(crate) fn of_chat(folders: &[Folder], chat: &Chat, waits: bool) -> Vec<i32> {
    folders
        .iter()
        .filter(|folder| folder.holds(chat, waits))
        .map(|folder| number(&folder.key))
        .collect()
}

fn find(live: &Live, folder: i32) -> Result<Folder> {
    let mut all = live.hub.folders().into_iter();
    all.find(|known| number(&known.key) == folder)
        .ok_or_else(|| Error::new("The folder is not there any more"))
}

/// The rules with each chat's id made by `id`.
fn with_ids(rules: &FolderRules, id: impl Fn(&str) -> Result<String>) -> Result<FolderRules> {
    let all = |chats: &[String]| {
        let ids = chats.iter().map(|chat| id(chat));
        ids.collect::<Result<Vec<String>>>()
    };
    Ok(FolderRules {
        title: rules.title.trim().to_owned(),
        chats: all(&rules.chats)?,
        without: all(&rules.without)?,
        ..rules.clone()
    })
}

#[async_trait]
impl<P: Protocol> EditFolders for Accounts<P> {
    async fn folder_rules(&self, id: &str, folder: i32) -> Result<FolderRules> {
        let live = self.live(id)?;
        let folder = find(&live, folder)?;
        with_ids(&folder.rules, |chat| Ok(live.hub.page_id(chat)))
    }

    fn shares(&self) -> bool {
        false
    }

    async fn save_folder(&self, id: &str, folder: Option<i32>, rules: &FolderRules) -> Result<i32> {
        let live = self.live(id)?;
        let rules = with_ids(rules, |chat| local(id, chat).map(str::to_owned))?;
        if rules.title.is_empty() {
            return Err(Error::new("A folder needs a name"));
        }
        if rules.channels || rules.bots {
            return Err(Error::new("This network has no channels or bots"));
        }
        if rules.chats.is_empty() && !(rules.contacts || rules.others || rules.groups) {
            return Err(Error::new("A folder needs a chat, or a kind of chats"));
        }
        let known = folder.map(|folder| find(&live, folder)).transpose()?;
        let key = known.as_ref().map(|known| known.key.as_str());
        Ok(number(&live.client.save_folder(key, &rules).await?))
    }

    async fn delete_folder(&self, id: &str, folder: i32) -> Result<()> {
        let live = self.live(id)?;
        let folder = find(&live, folder)?;
        live.client.delete_folder(&folder.key).await
    }

    async fn order_folders(&self, id: &str, folders: &[i32]) -> Result<()> {
        let live = self.live(id)?;
        let keys = folders.iter().map(|folder| Ok(find(&live, *folder)?.key));
        let keys: Vec<String> = keys.collect::<Result<_>>()?;
        if keys.len() != live.hub.folders().len() {
            return Err(Error::new("The folders have changed. Try again"));
        }
        live.client.order_folders(&keys).await
    }
}

#[async_trait]
impl<P: Protocol> Related for Accounts<P> {
    /// All of them at once.
    async fn common_groups(
        &self,
        id: &str,
        chat_id: &str,
        _next: Option<&str>,
    ) -> Result<NamedChats> {
        let live = self.live(id)?;
        let mut chats = Vec::new();
        for chat in live.client.common_groups(local(id, chat_id)?).await? {
            if let Some(row) = live.hub.find_chat(&chat)? {
                chats.push(NamedChat {
                    id: live.hub.page_id(&chat),
                    kind: row.kind(),
                    title: row.title,
                    members: 0,
                    photo: row.photo,
                    mini: None,
                });
            }
        }
        Ok(NamedChats {
            total: i32::try_from(chats.len()).unwrap_or(i32::MAX),
            chats,
            next: None,
        })
    }
}

#[async_trait]
impl<P: Protocol> PersonNotes for Accounts<P> {
    async fn person_note(&self, id: &str, user: &str) -> Result<String> {
        self.live(id)?.client.person_note(user).await
    }

    async fn set_person_note(&self, id: &str, user: &str, text: &str) -> Result<()> {
        let live = self.live(id)?;
        live.client.set_person_note(user, text.trim()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_holds_what_its_rules_say() {
        let mut folder = Folder {
            key: "k".into(),
            rules: FolderRules {
                chats: vec!["ann".into()],
                groups: true,
                without: vec!["club".into()],
                no_muted: true,
                ..FolderRules::default()
            },
        };
        let row = |id: &str, group| Chat {
            group,
            ..Chat::new(id)
        };
        let mut ann = row("ann", false);
        assert!(folder.holds(&ann, false));
        assert!(!folder.holds(&row("bob", false), false));
        assert!(folder.holds(&row("team", true), false));
        assert!(!folder.holds(&row("club", true), false));
        ann.muted = true;
        assert!(!folder.holds(&ann, true));
        folder.rules.no_muted = false;
        folder.rules.no_read = true;
        assert!(folder.holds(&ann, true));
        assert!(!folder.holds(&ann, false));
        assert_eq!(number("k"), number("k"));
        assert!(number("k") > 0 && number("k") != number("l"));
    }
}
