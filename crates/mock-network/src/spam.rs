//! Chats reported as spam and held apart (`reportSpam`), as Google Messages
//! has them. Of two people the other one is blocked too; a group is only
//! reported.

use async_trait::async_trait;
use crm_chat_core::{ChatKind, ChatPreview, PersonAction};
use crm_chat_network::{Error, Result, SpamReports};

use crate::network::{drop_member_event, MockNetwork};
use crate::people::Relations;
use crate::world::{State, Who, A};

fn relate(relations: &mut Relations, user: &str, action: PersonAction) -> Result<()> {
    if relations.actions(A, user).contains(&action) {
        relations.relate(A, user, action)
    } else {
        // Blocked, or let go, already.
        Ok(())
    }
}

impl State {
    fn hold_as_spam(&mut self, key: &str, spam: bool) -> Result<()> {
        let chat = self.chat_mut(key)?;
        let dialog = chat.kind == ChatKind::Dialog;
        if !dialog && chat.kind != ChatKind::Group {
            return Err(Error::new("Only a person's chat or a group is spam"));
        }
        chat.users.entry(A.into()).or_default().spam = spam;
        let other = chat.members.iter().find(|user| *user != A).cloned();
        let action = if spam {
            PersonAction::Block
        } else {
            PersonAction::Unblock
        };
        match other.filter(|_| dialog) {
            Some(user) => relate(&mut self.world.relations, &user, action),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl SpamReports for MockNetwork {
    async fn report_spam(&self, id: &str, chat_id: &str) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("report_spam")?;
            let (key, _) = state.parse_chat(id, chat_id)?;
            state.hold_as_spam(&key, true)?;
            drop_member_event(state, id, &key);
            Ok(())
        })
    }

    async fn spam_chats(&self, id: &str) -> Result<Vec<ChatPreview>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let chats = state.world.chats.values();
            let spam = chats.filter(|chat| chat.users.get(A).is_some_and(|own| own.spam));
            let mut rows: Vec<_> = spam
                .map(|chat| state.preview(chat, Who::device(id)))
                .collect();
            rows.sort_by_key(|row| std::cmp::Reverse(row.date));
            Ok(rows)
        })
    }

    async fn not_spam(&self, id: &str, chat_id: &str) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let (key, _) = state.parse_chat(id, chat_id)?;
            state.hold_as_spam(&key, false)?;
            state.refresh(&key);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::{Network as _, People as _};

    #[tokio::test]
    async fn a_reported_chat_is_apart_until_it_is_no_spam() {
        let dir = std::env::temp_dir().join(format!("crm-chat-mock-spam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let network = MockNetwork::new(dir);
        network.restore().await.expect("restored");
        let listed = || async {
            let rows = network.chat_previews(A).await.expect("rows");
            rows.iter().any(|row| row.id == "a:b")
        };
        assert!(listed().await);
        network.report_spam(A, "a:b").await.expect("reported");
        assert!(!listed().await);
        assert_eq!(network.spam_chats(A).await.expect("spam").len(), 1);
        let b = network.person(A, "b").await.expect("B");
        assert_eq!(b.relation, crm_chat_core::Relation::Blocked);
        network.not_spam(A, "a:b").await.expect("let go");
        assert!(listed().await);
        assert!(network.spam_chats(A).await.expect("spam").is_empty());
    }
}
