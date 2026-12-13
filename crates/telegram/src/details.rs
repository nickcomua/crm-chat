//! A message's details, as AyuGram's "Message details" and Telegram's own
//! apps show them: when it was sent and edited (to the second), its ids,
//! who sent it and from where it was forwarded, views, forwards and
//! replies, its self-destruct timer, its file, and a link to it where
//! Telegram has one (`getMessageLink`, supergroups and channels).
//!
//! Everything comes from TDLib's own copy (`getMessage`, `getUser`,
//! `getChat`, `getFile`, `getMessageProperties`), which costs no request
//! to Telegram except the link.

use serde::Serialize;
use tdlib_rs::{enums, functions, types};

use super::{chat_tdlib_id, media, public_error, Client, SERVER_ID_STEP};

/// Who sent a message, or whom a forward is from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsPeer {
    /// `user:<id>` or `chat:<id>`, as `Sender` has it.
    pub id: String,
    /// Telegram's id: a user's, or a chat's as its links and bots number it.
    pub number: String,
    pub name: String,
    /// The first active username, without the @; "" when there is none.
    pub username: String,
}

/// Where a forwarded message came from, and when it was first sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsForward {
    /// A known sender; absent for an account hidden in forwards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<DetailsPeer>,
    /// The name Telegram gives: a hidden account's, or a post's signature.
    pub name: String,
    pub date: i32,
}

/// A message's file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsFile {
    pub name: String,
    pub size: i64,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    /// Seconds.
    pub duration: i32,
    /// On this device already.
    pub downloaded: bool,
}

/// What "Details" shows about a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDetails {
    /// TDLib's id, as the page knows the message.
    pub id: String,
    /// Telegram's own number for it, as in its links; "" while it is being
    /// sent, and in a secret chat.
    pub message_id: String,
    /// The chat's id as Telegram's links and bots number it.
    pub chat_id: String,
    /// Unix seconds; `edit_date` is 0 when never edited.
    pub date: i32,
    pub edit_date: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender: Option<DetailsPeer>,
    /// A channel post's author, when the channel signs posts.
    pub signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forward: Option<DetailsForward>,
    pub views: i32,
    pub forwards: i32,
    pub replies: i32,
    /// Seconds from opening to destruction (0: once viewed), for
    /// self-destructing media.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_destruct: Option<i32>,
    /// Seconds until the chat's auto-delete removes it; 0 when it will not.
    pub auto_delete_in: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<DetailsFile>,
    /// A link to the message ("" where Telegram gives none), and whether
    /// anyone can open it (a public chat's) or only its members.
    pub link: String,
    pub link_public: bool,
}

/// Telegram's number for a TDLib message id, if Telegram has the message.
fn server_number(id: i64) -> String {
    if id > 0 && id % SERVER_ID_STEP == 0 {
        (id / SERVER_ID_STEP).to_string()
    } else {
        String::new()
    }
}

fn first_username(usernames: Option<&types::Usernames>) -> String {
    usernames
        .and_then(|names| names.active_usernames.first())
        .cloned()
        .unwrap_or_default()
}

/// A user's name and username, from TDLib's cache.
async fn user(user_id: i64, client_id: i32) -> DetailsPeer {
    let (name, username) = match functions::get_user(user_id, client_id).await {
        Ok(enums::User::User(user)) => {
            let name = format!("{} {}", user.first_name, user.last_name)
                .trim()
                .to_owned();
            (
                if name.is_empty() {
                    "Deleted Account".to_owned()
                } else {
                    name
                },
                first_username(user.usernames.as_ref()),
            )
        }
        Err(_) => (String::new(), String::new()),
    };
    DetailsPeer {
        id: format!("user:{user_id}"),
        number: user_id.to_string(),
        name,
        username,
    }
}

/// A chat's title and, for a public supergroup or channel, its username.
async fn chat(chat_id: i64, client_id: i32) -> DetailsPeer {
    let (name, username) = match functions::get_chat(chat_id, client_id).await {
        Ok(enums::Chat::Chat(chat)) => {
            let username = match chat.r#type {
                enums::ChatType::Supergroup(supergroup) => {
                    match functions::get_supergroup(supergroup.supergroup_id, client_id).await {
                        Ok(enums::Supergroup::Supergroup(supergroup)) => {
                            first_username(supergroup.usernames.as_ref())
                        }
                        Err(_) => String::new(),
                    }
                }
                _ => String::new(),
            };
            (chat.title, username)
        }
        Err(_) => (String::new(), String::new()),
    };
    DetailsPeer {
        id: format!("chat:{chat_id}"),
        number: chat_id.to_string(),
        name,
        username,
    }
}

async fn peer(sender: &enums::MessageSender, client_id: i32) -> DetailsPeer {
    match sender {
        enums::MessageSender::User(sender) => user(sender.user_id, client_id).await,
        enums::MessageSender::Chat(sender) => chat(sender.chat_id, client_id).await,
    }
}

async fn forward(info: &types::MessageForwardInfo, client_id: i32) -> DetailsForward {
    let (from, name) = match &info.origin {
        enums::MessageOrigin::User(origin) => (
            Some(user(origin.sender_user_id, client_id).await),
            String::new(),
        ),
        enums::MessageOrigin::HiddenUser(origin) => (None, origin.sender_name.clone()),
        enums::MessageOrigin::Chat(origin) => (
            Some(chat(origin.sender_chat_id, client_id).await),
            origin.author_signature.clone(),
        ),
        enums::MessageOrigin::Channel(origin) => (
            Some(chat(origin.chat_id, client_id).await),
            origin.author_signature.clone(),
        ),
    };
    DetailsForward {
        from,
        name,
        date: info.date,
    }
}

async fn file(content: &enums::MessageContent, client_id: i32) -> Option<DetailsFile> {
    let media = media::media_from_content(content)?;
    let downloaded = match functions::get_file(media.file_id, client_id).await {
        Ok(enums::File::File(file)) => file.local.is_downloading_completed,
        Err(_) => false,
    };
    Some(DetailsFile {
        name: media.name,
        size: media.size,
        mime: media.mime,
        width: media.width,
        height: media.height,
        duration: media.duration,
        downloaded,
    })
}

/// A sender's name for a voice or sticker is not its file's: only the
/// kinds Telegram names files for keep `name`.
fn named(content: &enums::MessageContent) -> bool {
    matches!(
        content,
        enums::MessageContent::MessageDocument(_)
            | enums::MessageContent::MessageAudio(_)
            | enums::MessageContent::MessageVideo(_)
            | enums::MessageContent::MessageAnimation(_)
    )
}

/// A link to the message, where Telegram allows one.
async fn link(chat_id: i64, message: &types::Message, client_id: i32) -> (String, bool) {
    let allowed = matches!(
        functions::get_message_properties(chat_id, message.id, client_id).await,
        Ok(enums::MessageProperties::MessageProperties(properties)) if properties.can_get_link
    );
    if !allowed {
        return (String::new(), false);
    }
    match functions::get_message_link(
        chat_id,
        message.id,
        0,
        0,
        String::new(),
        message.media_album_id != 0,
        false,
        client_id,
    )
    .await
    {
        Ok(enums::MessageLink::MessageLink(link)) => (link.link, link.is_public),
        Err(_) => (String::new(), false),
    }
}

impl Client {
    /// A message's details. A message Telegram no longer has (a kept copy
    /// of a deleted one) has none: the page shows what it kept.
    pub async fn message_details(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageDetails, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id
            .parse::<i64>()
            .map_err(|_| "message id is not a Telegram id".to_owned())?;
        let enums::Chat::Chat(td_chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let enums::Message::Message(message) =
            functions::get_message(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        let interaction = message.interaction_info.as_ref();
        let mut file = file(&message.content, client_id).await;
        if !named(&message.content) {
            if let Some(file) = file.as_mut() {
                file.name.clear();
            }
        }
        let (link, link_public) = link(td_chat_id, &message, client_id).await;
        let secret = matches!(td_chat.r#type, enums::ChatType::Secret(_));
        Ok(MessageDetails {
            id: message.id.to_string(),
            message_id: if secret {
                String::new()
            } else {
                server_number(message.id)
            },
            chat_id: td_chat_id.to_string(),
            date: message.date,
            edit_date: message.edit_date,
            sender: Some(peer(&message.sender_id, client_id).await),
            signature: message.author_signature.clone(),
            forward: match message.forward_info.as_ref() {
                Some(info) => Some(forward(info, client_id).await),
                None => None,
            },
            views: interaction.map_or(0, |info| info.view_count),
            forwards: interaction.map_or(0, |info| info.forward_count),
            replies: interaction
                .and_then(|info| info.reply_info.as_ref())
                .map_or(0, |reply| reply.reply_count),
            self_destruct: message.self_destruct_type.as_ref().map(|kind| match kind {
                enums::MessageSelfDestructType::Timer(timer) => timer.self_destruct_time,
                enums::MessageSelfDestructType::Immediately => 0,
            }),
            auto_delete_in: message.auto_delete_in.ceil() as i32,
            file,
            link,
            link_public,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegram_numbers_messages_it_has() {
        assert_eq!(server_number(5 * SERVER_ID_STEP), "5");
        // Still being sent: a temporary id between two of Telegram's.
        assert_eq!(server_number(5 * SERVER_ID_STEP + 3), "");
        assert_eq!(server_number(0), "");
    }

    #[test]
    fn details_reach_the_page_in_its_names() {
        let details = MessageDetails {
            id: "5242880".into(),
            message_id: "5".into(),
            chat_id: "-1001".into(),
            date: 1_700_000_000,
            edit_date: 0,
            sender: Some(DetailsPeer {
                id: "user:7".into(),
                number: "7".into(),
                name: "Ann".into(),
                username: "ann".into(),
            }),
            signature: String::new(),
            forward: None,
            views: 3,
            forwards: 0,
            replies: 1,
            self_destruct: None,
            auto_delete_in: 0,
            file: Some(DetailsFile {
                name: "notes.pdf".into(),
                size: 1024,
                mime: "application/pdf".into(),
                width: 0,
                height: 0,
                duration: 0,
                downloaded: false,
            }),
            link: "https://t.me/c/1/5".into(),
            link_public: false,
        };
        let value = serde_json::to_value(&details).expect("json");
        assert_eq!(value["messageId"], "5");
        assert_eq!(value["editDate"], 0);
        assert_eq!(value["autoDeleteIn"], 0);
        assert_eq!(value["linkPublic"], false);
        assert_eq!(value["file"]["mime"], "application/pdf");
        assert!(value.get("forward").is_none());
        assert!(value.get("selfDestruct").is_none());
    }
}
