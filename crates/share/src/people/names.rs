//! The names the person has for people, where no page runs: a notification
//! of a push says who it is as the app does, by the contact's name.

use std::collections::HashMap;
use std::path::Path;

use crm_chat_core::NoticeGroup;

use super::{Member, Stored};

/// Puts the contacts' names into notifications. `file` is the contacts'
/// (`Hub::people`); where it cannot be read the networks' names stay.
pub fn tell(file: &Path, groups: &mut [NoticeGroup]) {
    if groups.is_empty() {
        return;
    }
    let stored = std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Stored>(&bytes).ok());
    if let Some(stored) = stored {
        name(&stored, groups);
    }
}

fn name(stored: &Stored, groups: &mut [NoticeGroup]) {
    let mut by_chat: HashMap<&str, &str> = HashMap::new();
    let mut by_user: HashMap<(&str, &str), &str> = HashMap::new();
    for person in stored.people.iter().filter(|p| !p.name.is_empty()) {
        for member in &person.members {
            if !member.chat.is_empty() {
                by_chat.insert(&member.chat, &person.name);
                if !member.has_local_ids() {
                    by_user.insert((&member.account, member.peer()), &person.name);
                }
            }
            if !member.user.is_empty() {
                by_user.insert((&member.account, Member::bare(&member.user)), &person.name);
            }
        }
    }
    for group in groups {
        let theirs = by_chat.get(group.chat_id.as_str());
        if let Some(name) = theirs.filter(|_| !group.is_group) {
            (*name).clone_into(&mut group.title);
        }
        for notice in &mut group.notices {
            let name = if group.is_group {
                by_user.get(&(group.account.as_str(), Member::bare(&notice.sender_id)))
            } else {
                theirs
            };
            // An empty one says nobody: the line itself does.
            if let Some(name) = name.filter(|_| !notice.sender.is_empty()) {
                (*name).clone_into(&mut notice.sender);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crm_chat_core::{Notice, NoticeGroup};

    use super::super::{Joined, Member, Stored};
    use super::tell;

    fn group(chat: &str, is_group: bool, title: &str, from: &str, id: &str) -> NoticeGroup {
        NoticeGroup {
            account: "tg".to_owned(),
            group: 1,
            chat_id: chat.to_owned(),
            title: title.to_owned(),
            is_group,
            one: None,
            notices: vec![Notice {
                id: 1,
                date: 1,
                sender: from.to_owned(),
                sender_id: id.to_owned(),
                thread: None,
                text: "hello".to_owned(),
                label: false,
                silent: false,
            }],
        }
    }

    #[test]
    fn a_notification_says_the_contacts_name() {
        let folder =
            std::env::temp_dir().join(format!("crm-chat-names-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join(super::super::FILE);
        let mut told = vec![
            group("tg:7", false, "anna_x", "anna_x", "user:7"),
            group("tg:-100", true, "Garden", "anna_x", "user:7"),
            group("tg:-100", true, "Garden", "Someone", "user:8"),
            group("tg:-100", true, "Garden", "", "user:7"),
        ];
        let names = |told: &[NoticeGroup]| -> Vec<(String, String)> {
            told.iter()
                .map(|one| (one.title.clone(), one.notices[0].sender.clone()))
                .collect()
        };
        let before = names(&told);
        tell(&file, &mut told);
        assert_eq!(names(&told), before, "no contacts are kept yet");
        std::fs::write(&file, "{").expect("written");
        tell(&file, &mut told);
        assert_eq!(names(&told), before, "the file is damaged");
        let stored = Stored {
            people: vec![Joined {
                name: "Anna Gardener".to_owned(),
                members: vec![Member {
                    network: "telegram".to_owned(),
                    account: "tg".to_owned(),
                    chat: "tg:7".to_owned(),
                    name: "anna_x".to_owned(),
                    ..Member::default()
                }],
                ..Joined::default()
            }],
            ..Stored::default()
        };
        std::fs::write(&file, serde_json::to_vec(&stored).expect("json")).expect("written");
        tell(&file, &mut told);
        let own = |title: &str, sender: &str| (title.to_owned(), sender.to_owned());
        assert_eq!(
            names(&told),
            [
                own("Anna Gardener", "Anna Gardener"),
                own("Garden", "Anna Gardener"),
                own("Garden", "Someone"),
                own("Garden", ""),
            ]
        );
        std::fs::remove_dir_all(&folder).expect("the folder goes");
    }
}
