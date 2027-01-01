//! RCS groups: their name, who is in them, and who has read what is said
//! there. Everyone in one may rename it, add people and take them out:
//! Google's page offers these to all, and nothing says who made the group.
//! A group of MMS is only a list of numbers, which nobody changes.

use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_core::{
    AdminRight, Carriage, EditRule, GroupMember, MemberPage, MemberRole, Person, PersonAt, ReadBy,
    Relation, Role, Sender,
};
use crm_chat_network::{Error, Result};

use crate::client::Phone;
use crate::convert::{self, ME};
use crate::people::{private, Someone};
use crate::wire::{self, Action};

/// As Google's page has it.
const LONGEST_NAME: usize = 100;
/// Conversations a search is answered with at most.
const FOUND: i64 = 20;

/// Those a chat is with, as they are kept with it.
fn others(chat: &Chat) -> Vec<Someone> {
    let group = chat.extra["people"].as_array().into_iter().flatten();
    let all = group.chain(chat.extra.get("with"));
    all.map(Someone::kept).collect()
}

fn changes(chat: &Chat) -> bool {
    chat.group && !chat.left && chat.extra["rcs"] == true
}

impl Phone {
    pub(crate) fn role(&self, chat: &str) -> Result<Role> {
        let row = self.kept(chat)?;
        Ok(if row.left {
            Role::Left
        } else if changes(&row) {
            Role::Admin {
                rights: vec![AdminRight::ChangeInfo, AdminRight::Invite, AdminRight::Ban],
            }
        } else {
            Role::Member
        })
    }

    pub(crate) fn may_edit(&self, chat: &str) -> Result<EditRule> {
        Ok(EditRule {
            title: changes(&self.kept(chat)?),
            ..EditRule::default()
        })
    }

    /// Everyone, and none of them an admin: nothing says who made the group.
    pub(crate) fn everyone(&self, chat: &str) -> Result<Vec<(String, Role)>> {
        let page = self.people_of(chat)?;
        let mut everyone = Vec::new();
        for one in page.members {
            self.hub.person(&one.person.user, &one.person.name)?;
            everyone.push((one.person.user, Role::Member));
        }
        Ok(everyone)
    }

    /// Everyone at once: the phone hands a group over with its people.
    pub(crate) fn people_of(&self, chat: &str) -> Result<MemberPage> {
        let row = self.kept(chat)?;
        let with = private(self.hub.chats()?);
        let member = |person: Person| GroupMember {
            person,
            role: MemberRole::Member,
        };
        let mut members: Vec<GroupMember> = others(&row)
            .into_iter()
            .map(|one| {
                let direct = with.get(&one.user);
                member(one.person(direct))
            })
            .collect();
        if !row.left {
            let own = row.extra["own"].as_str().filter(|name| !name.is_empty());
            members.push(member(Person {
                user: ME.to_owned(),
                name: own.unwrap_or("You").to_owned(),
                relation: Relation::Me,
                ..Person::default()
            }));
        }
        Ok(MemberPage::whole(members))
    }

    fn changeable(&self, chat: &str) -> Result<Chat> {
        let row = self.kept(chat)?;
        if changes(&row) {
            Ok(row)
        } else {
            Err(Error::new("Only a group of RCS can be changed"))
        }
    }

    pub(crate) async fn rename_chat(&self, chat: &str, title: &str) -> Result<()> {
        self.changeable(chat)?;
        if title.chars().count() > LONGEST_NAME {
            return Err(Error::new("A group's name has 100 characters at most"));
        }
        self.change(wire::UpdateConversation {
            action: RENAME,
            conversation: chat.to_owned(),
            about: Some(wire::About {
                conversation: chat.to_owned(),
                number: None,
            }),
            name: Some(wire::NewName {
                name: title.to_owned(),
            }),
            ..Default::default()
        })
        .await
    }

    /// Asks the phone first whether they have RCS at all: without it they
    /// cannot be in the group. Nor is someone added who would end the
    /// group's encryption for all: that is for the phone itself to ask.
    pub(crate) async fn add(&self, chat: &str, user: &str) -> Result<()> {
        let row = self.changeable(chat)?;
        let someone = self.someone(user).await?;
        let same = |one: &Someone| one.user == someone.user || one.number == someone.number;
        if others(&row).iter().any(same) {
            return Err(Error::new("They are in this group already"));
        }
        self.awake().await?;
        let number = wire::Number {
            kind: 2,
            number: someone.number.clone(),
            again: someone.number,
            shown: None,
        };
        let sim = convert::sim_of(&row);
        let has: wire::HasRcs = self
            .ask(
                Action::AskRcs,
                &wire::AskRcs {
                    number: Some(number.clone()),
                    sim: sim.clone(),
                },
            )
            .await?;
        if !has.rcs {
            return Err(Error::new(format!(
                "{} has no RCS, so they cannot be in this group",
                someone.name
            )));
        }
        if row.extra["encrypted"] == true && !has.encrypts {
            return Err(Error::new(format!(
                "{} has no end-to-end encryption, and the group would lose it. Add them on your phone if you want that",
                someone.name
            )));
        }
        let add = wire::AddPerson {
            conversation: chat.to_owned(),
            number: Some(number),
            sim,
        };
        let done: wire::Added = self.ask(Action::AddPerson, &add).await?;
        if done.status != 1 {
            return Err(Error::new("Your phone did not add them"));
        }
        self.look_again(chat).await;
        Ok(())
    }

    pub(crate) async fn remove(&self, chat: &str, user: &str) -> Result<()> {
        let row = self.changeable(chat)?;
        let one = others(&row).into_iter().find(|one| one.user == user);
        let one = one.ok_or_else(|| Error::new("They are not in this group any more"))?;
        self.awake().await?;
        let remove = wire::RemovePerson {
            about: Some(wire::About {
                conversation: chat.to_owned(),
                number: None,
            }),
            person: Some(wire::PersonId {
                kind: 1,
                number: one.number,
                id: one.user,
            }),
        };
        let done: wire::Removed = self.ask(Action::RemovePerson, &remove).await?;
        if done.status != 1 {
            return Err(Error::new("Your phone did not take them out of the group"));
        }
        self.look_again(chat).await;
        Ok(())
    }

    /// The conversation as the phone has it now.
    pub(crate) async fn conversation(&self, chat: &str) -> Result<wire::Conversation> {
        let request = wire::GetConversation {
            conversation: chat.to_owned(),
        };
        let answer: wire::GotConversation = self.ask(Action::GetConversation, &request).await?;
        let mut conversation = answer.conversation.unwrap_or_default();
        convert::complete_conversation(&mut conversation);
        if conversation.id == chat {
            Ok(conversation)
        } else {
            Err(Error::new("Your phone does not have this chat any more"))
        }
    }

    /// After a change that is done. The phone tells of it too, a little later.
    async fn look_again(&self, chat: &str) {
        let now = match self.conversation(chat).await {
            Ok(conversation) => self.keep_chat(conversation).map(drop),
            Err(error) => Err(error),
        };
        if let Err(error) = now {
            tracing::debug!("a changed group was not fetched: {error}");
        }
    }

    /// The phone's own search: by a chat's name and by who is in it, also in
    /// chats too old to be listed here.
    pub(crate) async fn find(&self, query: &str) -> Result<Vec<String>> {
        if query.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let ask = wire::FindConversations {
            count: FOUND,
            query: query.to_owned(),
        };
        let found: wire::FoundConversations = self.ask(Action::FindConversations, &ask).await?;
        let mut ids = Vec::new();
        for mut conversation in found.conversations {
            convert::complete_conversation(&mut conversation);
            ids.push(conversation.id.clone());
            self.keep_chat(conversation)?;
        }
        Ok(ids)
    }

    /// In a group the phone has it as a sentence in its own language ("Read
    /// by Ann"): those named in it. Where none is, the sentence itself.
    pub(crate) fn readers(&self, message: &Message) -> Result<ReadBy> {
        let refused = |why: &str| ReadBy {
            refusal: why.to_owned(),
            ..ReadBy::default()
        };
        if convert::way_of(message) != Some(Carriage::Rcs) {
            return Ok(refused("SMS and MMS do not say who has read them"));
        }
        let row = self.kept(&message.chat)?;
        let words = message.extra["status"].as_str().unwrap_or_default();
        let read = row.read_out >= message.at;
        let people: Vec<PersonAt> = others(&row)
            .into_iter()
            .filter(|one| {
                let first = one.name.split_whitespace().next().unwrap_or_default();
                let named = |name: &str| !name.is_empty() && has_word(words, name);
                read && (!row.group || named(&one.name) || named(first))
            })
            .map(|one| PersonAt {
                reaction: String::new(),
                who: Sender {
                    id: one.user,
                    name: one.name,
                },
                at: 0,
            })
            .collect();
        if people.is_empty() && !words.is_empty() {
            return Ok(refused(&format!("Your phone says: {words}")));
        }
        Ok(ReadBy {
            people,
            refusal: String::new(),
        })
    }
}

const RENAME: i32 = 17;

/// Whether `text` has `name` as words of its own, not as a part of one.
fn has_word(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        let within = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        !within(before) && !within(after)
    })
}

#[cfg(test)]
mod tests {
    use super::has_word;

    #[test]
    fn a_name_is_found_as_a_whole() {
        assert!(has_word("Read by Ann, Bob", "Ann"));
        assert!(has_word("Read by Ann, Bob", "Bob"));
        assert!(!has_word("Read by Anna", "Ann"));
        assert!(!has_word("", "Ann"));
        assert!(has_word("Прочитали: Аня и Боб", "Аня"));
    }
}
