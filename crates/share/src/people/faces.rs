//! Whose photo stands for somebody in a notification, where no page runs: as
//! the page's (`photoChatOf` in `web/src/contactBook.ts`), the one chosen for
//! the contact.

use std::collections::HashMap;
use std::path::Path;

use super::{Joined, Member, Stored};
use crate::faces::Place;

/// The contacts' photos, by who they are on each account.
#[derive(Default)]
pub(crate) struct Chosen {
    by_chat: HashMap<String, Place>,
    by_user: HashMap<(String, String), Vec<Place>>,
}

fn place(member: &Member) -> Place {
    Place {
        network: member.network.clone(),
        account: member.account.clone(),
        key: member.chat.clone(),
        member: None,
    }
}

impl Chosen {
    /// `data` is the app's data folder; nobody where the contacts cannot be
    /// read.
    pub fn read(data: &Path) -> Self {
        std::fs::read(data.join(super::FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Stored>(&bytes).ok())
            .map(|stored| Self::of(&stored.people))
            .unwrap_or_default()
    }

    fn of(people: &[Joined]) -> Self {
        let mut all = Self::default();
        for person in people {
            let with_chat = || person.members.iter().filter(|m| !m.chat.is_empty());
            let chosen = with_chat().find(|member| member.key() == person.photo);
            for member in &person.members {
                if let (Some(chosen), false) = (chosen, member.chat.is_empty()) {
                    all.by_chat.insert(member.chat.clone(), place(chosen));
                }
                // In a group: the chosen one, else that of their chat here,
                // else of any other chat with them.
                let here = Some(member).filter(|member| !member.chat.is_empty());
                let mut places: Vec<Place> = Vec::new();
                for one in chosen.into_iter().chain(here).chain(with_chat()).map(place) {
                    if !places.contains(&one) {
                        places.push(one);
                    }
                }
                let mut ids = vec![Member::bare(&member.user)];
                if !member.has_local_ids() {
                    ids.push(member.peer());
                }
                for id in ids.into_iter().filter(|id| !id.is_empty()) {
                    all.by_user
                        .insert((member.account.clone(), id.to_owned()), places.clone());
                }
            }
        }
        all
    }

    pub fn of_chat(&self, chat: &str) -> Option<Place> {
        self.by_chat.get(chat).cloned()
    }

    pub fn of_user(&self, account: &str, sender: &str) -> Vec<Place> {
        let key = (account.to_owned(), Member::bare(sender).to_owned());
        self.by_user.get(&key).cloned().unwrap_or_default()
    }
}
