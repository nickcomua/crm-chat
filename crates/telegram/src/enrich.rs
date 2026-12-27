//! Names and previews TDLib's update loop cannot add: who wrote a message,
//! who a forward is from, and the text of the message a reply answers. The
//! names come from TDLib's local cache of users and chats, so a page of
//! history costs no requests to Telegram, except for a replied message
//! TDLib has not stored.

use std::collections::HashMap;

use crm_chat_core::ServiceEvent;
use tdlib_rs::{enums, functions};

use super::{sender_ref, Message};

/// A replied message's text is cut to this many characters.
const REPLY_TEXT: usize = 120;

/// Names looked up during one call, by `user:<id>` or `chat:<id>`.
#[derive(Default)]
pub struct Names(HashMap<String, String>, Option<String>);

impl Names {
    /// This account, as a `Sender::id`.
    async fn me(&mut self, client_id: i32) -> String {
        if self.1.is_none() {
            self.1 = match functions::get_me(client_id).await {
                Ok(enums::User::User(me)) => Some(format!("user:{}", me.id)),
                Err(_) => None,
            };
        }
        self.1.clone().unwrap_or_default()
    }

    /// A user's full name, or a chat's title; "" when TDLib does not know it.
    pub async fn of(&mut self, reference: &str, client_id: i32) -> String {
        if let Some(name) = self.0.get(reference) {
            return name.clone();
        }
        let name = match reference.split_once(':') {
            Some(("user", id)) => match id.parse::<i64>() {
                Ok(id) => match functions::get_user(id, client_id).await {
                    Ok(enums::User::User(user)) => crate::service::full_name(&user),
                    Err(_) => String::new(),
                },
                Err(_) => String::new(),
            },
            Some(("chat", id)) => match id.parse::<i64>() {
                Ok(id) => match functions::get_chat(id, client_id).await {
                    Ok(enums::Chat::Chat(chat)) => chat.title,
                    Err(_) => String::new(),
                },
                Err(_) => String::new(),
            },
            _ => String::new(),
        };
        self.0.insert(reference.to_owned(), name.clone());
        name
    }
}

/// The first line of a text, short enough for a reply's quote.
pub fn quote_text(text: &str) -> String {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let mut quoted: String = line.trim().chars().take(REPLY_TEXT).collect();
    if line.trim().chars().count() > REPLY_TEXT {
        quoted.push('…');
    }
    quoted
}

/// Fills in author names, forward names and reply previews. `td_chat_id`
/// is the chat the messages are in; replies to messages among them are
/// answered from them, others from TDLib.
pub async fn enrich(messages: &mut [Message], td_chat_id: i64, client_id: i32) {
    enrich_with(messages, td_chat_id, client_id, &mut Names::default()).await;
}

/// `enrich` with names already looked up in this call.
pub async fn enrich_with(
    messages: &mut [Message],
    td_chat_id: i64,
    client_id: i32,
    names: &mut Names,
) {
    let known: HashMap<String, (String, String, bool)> = messages
        .iter()
        .map(|message| {
            (
                message.id.clone(),
                (
                    message
                        .sender
                        .as_ref()
                        .map(|sender| sender.id.clone())
                        .unwrap_or_default(),
                    message.text.clone(),
                    message.label,
                ),
            )
        })
        .collect();
    for message in messages.iter_mut() {
        enrich_one(message, td_chat_id, client_id, names, &known).await;
    }
}

/// Names those who added options to a poll.
pub async fn name_poll(poll: &mut crm_chat_core::Poll, names: &mut Names, client_id: i32) {
    for by in poll
        .options
        .iter_mut()
        .filter_map(|option| option.by.as_mut())
    {
        by.name = names.of(&by.id, client_id).await;
    }
}

async fn enrich_one(
    message: &mut Message,
    td_chat_id: i64,
    client_id: i32,
    names: &mut Names,
    known: &HashMap<String, (String, String, bool)>,
) {
    if let Some(sender) = message.sender.as_mut() {
        if sender.name.is_empty() {
            sender.name = names.of(&sender.id, client_id).await;
        }
    }
    if let Some(forward) = message.forward.as_mut() {
        if forward.from.is_empty() && !forward.source.is_empty() {
            forward.from = names.of(&forward.source, client_id).await;
        }
    }
    if message.service.is_some() {
        if let Some(ServiceEvent::Added { who } | ServiceEvent::Removed { who }) =
            message.service.as_mut()
        {
            for person in who {
                person.name = names.of(&person.id, client_id).await;
            }
        }
        message.tell(&names.me(client_id).await);
        // A pin's `reply` is the pinned message: the line says enough.
        message.reply = None;
        return;
    }
    if let Some(extras) = message.extras.as_mut() {
        crate::extras::name(extras, names, client_id).await;
    }
    if let Some(poll) = message.poll.as_mut() {
        name_poll(poll, names, client_id).await;
    }
    let Some(reply) = message.reply.as_mut() else {
        return;
    };
    if reply.message_id.is_empty() {
        // Its chat is not to be seen from here: only whose it was.
        if reply.sender.starts_with("user:") || reply.sender.starts_with("chat:") {
            reply.sender = names.of(&reply.sender, client_id).await;
        }
        reply.text = quote_text(&reply.text);
        return;
    }
    if reply.chat_id.is_empty() {
        if let Some((sender, text, label)) = known.get(&reply.message_id) {
            if reply.sender_id.is_empty() {
                reply.sender_id.clone_from(sender);
            }
            if reply.sender.is_empty() {
                reply.sender = names.of(sender, client_id).await;
            }
            if reply.text.is_empty() {
                reply.text = quote_text(text);
                reply.label = *label;
            }
            return;
        }
    }
    if !reply.sender.is_empty() && !reply.text.is_empty() {
        reply.text = quote_text(&reply.text);
        return;
    }
    let chat = if reply.chat_id.is_empty() {
        td_chat_id
    } else {
        reply.chat_id.parse().unwrap_or(td_chat_id)
    };
    let Ok(id) = reply.message_id.parse::<i64>() else {
        return;
    };
    match functions::get_message(chat, id, client_id).await {
        Ok(enums::Message::Message(original)) => {
            let sender = sender_ref(&original.sender_id);
            if reply.sender.is_empty() {
                reply.sender = names.of(&sender, client_id).await;
            }
            if reply.sender_id.is_empty() {
                reply.sender_id = sender;
            }
            if reply.text.is_empty() {
                reply.label = crate::is_label(&original.content);
                reply.text = quote_text(&crate::rich::preview_text(original.content));
            }
        }
        Err(_) => {
            if reply.text.is_empty() {
                reply.text = crate::DELETED_REPLY.to_owned();
                reply.label = true;
            }
        }
    }
    reply.text = quote_text(&reply.text);
}

#[cfg(test)]
mod tests {
    use super::quote_text;

    #[test]
    fn a_quote_is_the_first_line_cut_short() {
        assert_eq!(quote_text("\n  hello there \nsecond"), "hello there");
        let long = "x".repeat(200);
        let quoted = quote_text(&long);
        assert_eq!(quoted.chars().count(), 121);
        assert!(quoted.ends_with('…'));
    }
}
