//! Spam and blocked numbers, as Messages for web has them under "Spam &
//! blocked": the phone keeps those conversations in folders of their own.

use crm_chat_account_kit::model::Chat;
use crm_chat_core::Named;
use crm_chat_network::{Error, Result};
use serde_json::json;

use crate::client::{number_of, Phone, BLOCK_AND_REPORT, CHATS, REPORT, UNBLOCK};
use crate::people::Someone;
use crate::wire::{self, Action};

/// The folders of spam and of blocked numbers.
const SPAM: i32 = 5;
const BLOCKED: i32 = 6;
/// Pages of either asked for.
const PAGES: usize = 4;

impl Phone {
    /// Has the phone hand over what it keeps apart: it does not by itself.
    async fn look_apart(&self) -> Result<()> {
        self.awake().await?;
        for folder in [SPAM, BLOCKED] {
            let mut cursor = None;
            for _ in 0..PAGES {
                let page: wire::Conversations = self
                    .ask(
                        Action::ListConversations,
                        &wire::ListConversations {
                            count: CHATS,
                            folder,
                            cursor: cursor.clone(),
                        },
                    )
                    .await?;
                let empty = page.conversations.is_empty();
                for conversation in page.conversations {
                    self.keep_chat(conversation)?;
                }
                if empty || page.cursor.is_none() || page.cursor == cursor {
                    break;
                }
                cursor = page.cursor;
            }
        }
        Ok(())
    }

    pub(crate) async fn spam(&self) -> Result<Vec<String>> {
        self.look_apart().await?;
        let rows = self.hub.chats()?.into_iter();
        let spam = rows.filter(|row| row.extra["spam"] == true);
        Ok(spam.map(|row| row.id).collect())
    }

    /// The numbers the phone says are blocked, and those of its blocked
    /// conversations.
    pub(crate) async fn blocked_numbers(&self) -> Result<Vec<Named>> {
        self.look_apart().await?;
        let answer: wire::Blocked = self
            .ask(Action::ListBlocked, &wire::ListBlocked { count: 0 })
            .await?;
        let rows = self.hub.chats()?;
        let of_chats = rows
            .iter()
            .filter(|row| !row.group && row.extra["blocked"] == true)
            .map(|row| Someone::kept(&row.extra["with"]));
        let mut numbers: Vec<String> = Vec::new();
        let mut blocked = Vec::new();
        for one in of_chats.chain(answer.contacts.iter().filter_map(Someone::contact)) {
            if one.user.is_empty() || numbers.contains(&one.number) {
                continue;
            }
            blocked.push(Named {
                user: one.user,
                name: one.name,
            });
            numbers.push(one.number);
        }
        blocked.sort_by_key(|one| one.name.to_lowercase());
        Ok(blocked)
    }

    /// Reports the conversation to Google, which may tell the carrier. One
    /// person is blocked too; of a group nobody is.
    pub(crate) async fn report(&self, chat: &str) -> Result<()> {
        let row = self.row(chat)?;
        let (action, number) = if row.group {
            (REPORT, None)
        } else {
            (BLOCK_AND_REPORT, number_of(&row))
        };
        self.act(chat, action, number).await?;
        self.hub.chat(chat, |row| {
            row.extra["spam"] = json!(true);
            row.left = true;
        })
    }

    /// The phone has one request for this and for unblocking.
    pub(crate) async fn no_spam(&self, chat: &str) -> Result<()> {
        let row = self.row(chat)?;
        self.act(chat, UNBLOCK, number_of(&row)).await?;
        self.hub.chat(chat, |row| {
            row.extra["spam"] = json!(false);
            row.extra["blocked"] = json!(false);
            row.left = false;
        })
    }

    fn row(&self, chat: &str) -> Result<Chat> {
        let row = self.hub.find_chat(chat)?;
        row.ok_or_else(|| Error::new("This chat is not here any more"))
    }
}
