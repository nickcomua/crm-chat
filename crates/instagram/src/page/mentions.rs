//! People named in a message: "@" and their username. Instagram marks where
//! each name stands, in UTF-16 units as its web client counts, with the id
//! messages know the person by.

use crm_chat_core::{self as core, Entity, EntityKind};

use super::{local, lock, Accounts, ChatKind, Live};
use crate::api::MentionRange;
use crate::client::Outgoing;
use crate::model::{Named, User};
use crate::{Client, Error};

/// How many people are suggested at a time.
const SUGGESTED: usize = 20;

fn units(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

/// Where a text names one of `people`, and whom.
fn named<'a>(text: &str, people: &'a [User]) -> Vec<(Named, &'a User)> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices('@') {
        // Not one inside a word or an e-mail address.
        if text[..at].ends_with(|char: char| char.is_alphanumeric() || char == '_') {
            continue;
        }
        let rest = &text[at + 1..];
        let end = rest
            .find(|char: char| !char.is_ascii_alphanumeric() && char != '.' && char != '_')
            .unwrap_or(rest.len());
        // A full stop after a name ends the sentence.
        let name = rest[..end].trim_end_matches('.');
        let person = people
            .iter()
            .find(|person| !name.is_empty() && person.username.eq_ignore_ascii_case(name));
        if let Some(person) = person {
            let named = Named {
                offset: units(&text[..at]),
                length: units(name) + 1,
                user: person.id.clone(),
            };
            found.push((named, person));
        }
    }
    found
}

/// Names in a text as the page marks them.
pub(super) fn entities(named: &[Named]) -> Vec<Entity> {
    named
        .iter()
        .map(|named| Entity {
            offset: named.offset,
            length: named.length,
            kind: EntityKind::MentionName {
                user_id: named.user.clone(),
            },
        })
        .collect()
}

/// Whether `query` begins a word of their name, or their username.
fn begins(person: &User, query: &str) -> bool {
    let query = query.to_lowercase();
    let name = person.name.to_lowercase();
    name.starts_with(&query)
        || name.split_whitespace().any(|word| word.starts_with(&query))
        || person.username.to_lowercase().starts_with(&query)
}

impl Live {
    /// Everybody in a group, this account last; nobody in another chat.
    fn people_in(&self, chat: &str) -> Vec<User> {
        let overview = lock(&self.overview);
        let group = overview
            .chats
            .iter()
            .find(|row| row.id == chat && row.kind == ChatKind::Group);
        let Some(group) = group else {
            return Vec::new();
        };
        let mut people = group.members.clone();
        people.push(User {
            id: overview.user_id.clone(),
            username: overview.username.clone(),
            name: overview.name.clone(),
            interop: overview.me.clone(),
            ..User::default()
        });
        people
    }

    /// The names a text of this chat holds, as the page marks them.
    pub(super) fn names_in(&self, chat: &str, text: &str) -> Vec<Entity> {
        let people = self.people_in(chat);
        let named = named(text, &people);
        let named: Vec<Named> = named.into_iter().map(|(named, _)| named).collect();
        entities(&named)
    }

    /// Sends a text with the group's members it names marked in it.
    pub(super) async fn send_written(
        &self,
        client: &Client,
        otid: &str,
        chat: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<String, Error> {
        let people = self.people_in(chat);
        let mut mentions = Vec::new();
        for (named, person) in named(text, &people) {
            let known = person.interop.clone();
            let fbid = if known.is_empty() {
                client.interop_of(chat, &person.id).await?
            } else {
                known
            };
            if !fbid.is_empty() {
                mentions.push(MentionRange {
                    offset: named.offset,
                    length: named.length,
                    fbid,
                });
            }
        }
        let written = Outgoing {
            reply_to,
            mentions: &mentions,
            ..Outgoing::text(text)
        };
        client.send_text_as(otid, chat, &written).await
    }
}

impl Accounts {
    /// The group's people whose name or username begins with `query`.
    pub async fn mentionable(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<core::Mentionable>, String> {
        let live = self.live(id).await?;
        let mut people = live.people_in(local(id, chat_id)?);
        // Not this account itself.
        people.pop();
        Ok(people
            .into_iter()
            .filter(|person| !person.username.is_empty() && begins(person, query))
            .take(SUGGESTED)
            .map(|person| core::Mentionable {
                name: person.shown_name().to_owned(),
                photo: live.picture(person.picture.as_deref()),
                insert: format!("@{}", person.username),
                user: person.id,
                username: person.username,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str, username: &str, name: &str) -> User {
        User {
            id: id.into(),
            username: username.into(),
            name: name.into(),
            ..User::default()
        }
    }

    #[test]
    fn a_username_after_an_at_names_them() {
        let people = [person("1", "zoe.k", "Zoë"), person("2", "zoe", "Other")];
        let at = |text: &str| -> Vec<(i32, i32, String)> {
            let found = named(text, &people).into_iter();
            found
                .map(|(named, _)| (named.offset, named.length, named.user))
                .collect()
        };
        assert_eq!(at("@zoe.k look"), [(0, 6, "1".into())]);
        // The emoji takes two UTF-16 units; the full stop is the sentence's.
        assert_eq!(at("😀 ask @Zoe."), [(7, 4, "2".into())]);
        assert_eq!(at("(@zoe, @zoe.k)").len(), 2);
        assert!(at("mail me@zoe.k, @zoey, @").is_empty());
    }

    #[test]
    fn suggestions_go_by_the_beginning_of_a_name() {
        let ann = person("1", "sunny", "Ann Lee");
        assert!(begins(&ann, "") && begins(&ann, "an"));
        assert!(begins(&ann, "LEE") && begins(&ann, "sun"));
        assert!(!begins(&ann, "nn"));
    }
}
