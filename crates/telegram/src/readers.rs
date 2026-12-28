//! Who has read a message of this account's, and when. Telegram tells it for
//! a while after sending: in small groups who (`getMessageViewers`), in a
//! private chat when (`getMessageReadDate`), unless one of the two hides it.

use tdlib_rs::enums::{self, MessageReadDate};
use tdlib_rs::functions;

use crm_chat_core::{PersonAt, ReadBy, Sender};

use crate::actions::message_id;
use crate::enrich::Names;
use crate::{chat_tdlib_id, public_error, Client};

/// What the read date of a private message says: the moment (0 for not
/// read), or why there is none.
fn read_at(date: &MessageReadDate) -> Result<i32, &'static str> {
    match date {
        MessageReadDate::Read(read) => Ok(read.read_date),
        MessageReadDate::Unread => Ok(0),
        MessageReadDate::TooOld => Err("The message is too old: Telegram no longer says when"),
        MessageReadDate::UserPrivacyRestricted => Err("They hide when they read messages"),
        MessageReadDate::MyPrivacyRestricted => {
            Err("You hide your own last seen or read time, so Telegram does not show you theirs")
        }
    }
}

impl Client {
    pub async fn read_by(&self, id: &str, chat_id: &str, message: &str) -> Result<ReadBy, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        let enums::MessageProperties::MessageProperties(may) =
            functions::get_message_properties(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        let mut names = Names::default();
        if may.can_get_read_date {
            let date = functions::get_message_read_date(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
            return Ok(match read_at(&date) {
                Ok(0) => ReadBy::default(),
                Ok(at) => {
                    let who = format!("user:{td_chat_id}");
                    ReadBy {
                        people: vec![PersonAt {
                            reaction: String::new(),
                            who: Sender {
                                name: names.of(&who, client_id).await,
                                id: who,
                            },
                            at,
                        }],
                        refusal: String::new(),
                    }
                }
                Err(refusal) => ReadBy {
                    people: Vec::new(),
                    refusal: refusal.to_owned(),
                },
            });
        }
        if !may.can_get_viewers {
            return Ok(ReadBy {
                people: Vec::new(),
                refusal: "Telegram says this only for a few days, and in small groups".into(),
            });
        }
        let enums::MessageViewers::MessageViewers(found) =
            functions::get_message_viewers(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        let mut people = Vec::new();
        for viewer in found.viewers {
            let who = format!("user:{}", viewer.user_id);
            people.push(PersonAt {
                reaction: String::new(),
                who: Sender {
                    name: names.of(&who, client_id).await,
                    id: who,
                },
                at: viewer.view_date,
            });
        }
        people.sort_by_key(|person| std::cmp::Reverse(person.at));
        Ok(ReadBy {
            people,
            refusal: String::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tdlib_rs::types;

    #[test]
    fn a_hidden_read_time_says_who_hides_it() {
        let read = MessageReadDate::Read(types::MessageReadDateRead { read_date: 5 });
        assert_eq!(read_at(&read), Ok(5));
        assert_eq!(read_at(&MessageReadDate::Unread), Ok(0));
        assert!(read_at(&MessageReadDate::UserPrivacyRestricted)
            .is_err_and(|why| why.starts_with("They hide")));
        assert!(read_at(&MessageReadDate::MyPrivacyRestricted)
            .is_err_and(|why| why.starts_with("You hide")));
    }
}
