//! Stickers and forwarded messages: the servers' own stickers for the
//! sticker panel, sending one, and Discord's forward.
//!
//! A server's stickers come with the gateway's `READY`. Each server that has
//! any is a pack. Without Nitro Discord takes a sticker only in the server
//! it is from; the refusal is told as it is, and `crates/share` then sends
//! the sticker as a picture.
//!
//! What Discord takes is in its public documentation (docs.discord.com,
//! "Message" and "Sticker" resources): `sticker_ids`, and a
//! `message_reference` of type 1 for a forward.

use crm_chat_core::{Forward, ForwardTarget, Message, StickerItem, StickerPack};
use crm_chat_network::{Error, Forwards, Result, Stickers};
use serde::Deserialize;
use twilight_model::channel::message::sticker::{MessageSticker, StickerFormatType};

use crate::client::Client;
use crate::model::{Media, MediaKind};
use crate::page::{paced_pause, Accounts};
use crate::proto::rest::{CreateMessageRequest, MessageReferenceRequest};
use crate::snowflake;

/// Stickers are shown this large in Discord.
const SIDE: u32 = 160;

/// Where a sticker's file is, its extension and its type. Discord's own
/// site serves the Lottie ones.
pub fn source(id: &str, format: StickerFormatType) -> (String, &'static str, &'static str) {
    match format {
        StickerFormatType::Lottie => (
            format!("https://discord.com/stickers/{id}.json"),
            "json",
            "application/json",
        ),
        StickerFormatType::Gif => (
            format!("https://media.discordapp.net/stickers/{id}.gif"),
            "gif",
            "image/gif",
        ),
        _ => (
            format!("https://media.discordapp.net/stickers/{id}.png?size=320"),
            "png",
            "image/png",
        ),
    }
}

/// The sticker a file's address names, of those [`source`] makes.
pub fn id_in(url: &str) -> Option<&str> {
    let (_, name) = url.split_once("/stickers/")?;
    let id = name.split('.').next()?;
    (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())).then_some(id)
}

/// A message's sticker.
pub fn media(sticker: &MessageSticker) -> Media {
    let id = sticker.id.get().to_string();
    let (url, extension, mime) = source(&id, sticker.format_type);
    Media {
        id,
        kind: MediaKind::Sticker,
        url,
        proxy_url: None,
        filename: format!("{}.{extension}", sticker.name),
        mime: mime.to_owned(),
        size: 0,
        width: Some(SIDE),
        height: Some(SIDE),
        duration_secs: None,
        waveform: Vec::new(),
        spoiler: false,
    }
}

/// A server's sticker as `READY` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ServerSticker {
    pub id: String,
    pub name: String,
    /// The emoji it stands for, or that emoji's name.
    #[serde(default)]
    pub tags: String,
    pub format_type: StickerFormatType,
    #[serde(default = "yes")]
    pub available: bool,
}

fn yes() -> bool {
    true
}

/// The stickers of a server's list this client can read: one it cannot must
/// not cost the whole `READY`.
pub fn readable(list: &[serde_json::Value]) -> Vec<ServerSticker> {
    list.iter()
        .filter_map(|sticker| serde_json::from_value::<ServerSticker>(sticker.clone()).ok())
        .filter(|sticker| sticker.available)
        .collect()
}

/// A server and its stickers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerStickers {
    pub server: String,
    pub title: String,
    pub stickers: Vec<ServerSticker>,
}

impl Client {
    pub async fn server_stickers(&self) -> Vec<ServerStickers> {
        self.state().read().await.stickers.clone()
    }

    pub async fn send_sticker(
        &self,
        target: &str,
        sticker: &str,
        reply_to: Option<&str>,
    ) -> crate::Result<crate::model::Message> {
        let sticker = snowflake::parse_id(sticker)?.to_string();
        let (_, channel) = snowflake::parse_target_id(target)?;
        let message_reference = match reply_to {
            Some(message) => Some(MessageReferenceRequest {
                kind: 0,
                channel_id: Some(channel.to_string()),
                message_id: snowflake::parse_id(message)?.to_string(),
                guild_id: self.resolve_forum_id(target).await?,
                fail_if_not_exists: false,
            }),
            None => None,
        };
        self.post(target, vec![sticker], message_reference).await
    }

    /// Discord's own forward: the message as it is now, under "Forwarded".
    pub async fn forward(
        &self,
        from: &str,
        message: &str,
        to: &str,
    ) -> crate::Result<crate::model::Message> {
        let (_, channel) = snowflake::parse_target_id(from)?;
        let reference = MessageReferenceRequest {
            kind: 1,
            channel_id: Some(channel.to_string()),
            message_id: snowflake::parse_id(message)?.to_string(),
            guild_id: self.resolve_forum_id(from).await?,
            fail_if_not_exists: true,
        };
        self.post(to, Vec::new(), Some(reference)).await
    }

    async fn post(
        &self,
        target: &str,
        sticker_ids: Vec<String>,
        message_reference: Option<MessageReferenceRequest>,
    ) -> crate::Result<crate::model::Message> {
        let (_, channel) = snowflake::parse_target_id(target)?;
        let body = CreateMessageRequest {
            content: None,
            nonce: snowflake::generate_nonce(),
            tts: false,
            flags: None,
            message_reference,
            attachments: Vec::new(),
            sticker_ids,
            poll: None,
            allowed_mentions: None,
        };
        let sent = self.rest().create_message(channel, &body).await?;
        let own = self.self_user_id().await;
        let server = self.resolve_forum_id(target).await?;
        Ok(crate::model::message_from_wire(
            &sent,
            &own,
            server.as_deref(),
        ))
    }
}

/// The emoji among a sticker's tags: some are an emoji's name instead.
fn emoji(tags: &str) -> &str {
    let tag = tags.split(',').next().unwrap_or("").trim();
    if tag.is_ascii() {
        ""
    } else {
        tag
    }
}

impl Accounts {
    async fn packs(&self, id: &str) -> Result<Vec<StickerPack>> {
        let servers = self.server_stickers(id).await?;
        let packs = servers.into_iter().map(|(server, files)| {
            let stickers: Vec<StickerItem> = server
                .stickers
                .iter()
                .zip(files)
                .map(|(sticker, file_id)| StickerItem {
                    file_id,
                    thumb_file_id: None,
                    emoji: emoji(&sticker.tags).to_owned(),
                    name: sticker.name.clone(),
                    mime: source(&sticker.id, sticker.format_type).2.to_owned(),
                    width: SIDE as i32,
                    height: SIDE as i32,
                    set_id: server.server.clone(),
                })
                .collect();
            StickerPack {
                id: server.server,
                title: server.title,
                name: String::new(),
                installed: true,
                archived: false,
                official: false,
                count: i32::try_from(stickers.len()).unwrap_or(i32::MAX),
                cover: stickers.first().cloned(),
                stickers,
            }
        });
        Ok(packs.collect())
    }
}

#[crm_chat_network::async_trait]
impl Stickers for Accounts {
    async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>> {
        let mut packs = self.packs(id).await?;
        for pack in &mut packs {
            pack.stickers.clear();
        }
        Ok(packs)
    }

    async fn sticker_pack(&self, id: &str, set: &str) -> Result<StickerPack> {
        self.packs(id)
            .await?
            .into_iter()
            .find(|pack| pack.id == set)
            .ok_or_else(|| Error::new("This server has no stickers here."))
    }

    async fn sticker_pack_named(&self, _id: &str, _name: &str) -> Result<StickerPack> {
        Err(Error::unsupported("sticker packs by name"))
    }

    fn public_packs(&self) -> bool {
        false
    }

    /// Discord keeps them in its apps' settings, which are not read; the
    /// app's own recent stickers take their place.
    async fn recent_stickers(&self, _id: &str) -> Result<Vec<StickerItem>> {
        Ok(Vec::new())
    }

    async fn set_sticker_pack_installed(
        &self,
        _id: &str,
        _set: &str,
        _installed: bool,
    ) -> Result<()> {
        Err(Error::new(
            "A server's stickers come and go with being in the server.",
        ))
    }

    async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
    ) -> Result<Message> {
        Ok(self
            .send_server_sticker(id, chat_id, sticker.file_id, reply_to)
            .await?)
    }
}

#[crm_chat_network::async_trait]
impl Forwards for Accounts {
    /// One request for each: Discord forwards messages one at a time.
    async fn forward_messages(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
    ) -> Result<Vec<Message>> {
        let mut sent = Vec::with_capacity(message_ids.len());
        for (at, message) in crate::page::whole(message_ids).into_iter().enumerate() {
            if at > 0 {
                paced_pause().await;
            }
            sent.extend(
                self.forward_message(id, from_chat_id, message, to_chat_id)
                    .await?,
            );
        }
        Ok(sent)
    }

    /// Discord tells that a message was forwarded, not from where to here.
    fn names_origin(&self) -> bool {
        false
    }

    async fn forward_target(&self, _id: &str, _forward: &Forward) -> Result<ForwardTarget> {
        Err(Error::new("Discord does not say where this came from."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sticker_is_found_by_its_files_address() {
        for format in [
            StickerFormatType::Png,
            StickerFormatType::Apng,
            StickerFormatType::Lottie,
            StickerFormatType::Gif,
        ] {
            let (url, extension, _) = source("749054660769218631", format);
            assert_eq!(id_in(&url), Some("749054660769218631"), "{url}");
            assert!(url.contains(&format!(".{extension}")));
        }
        assert_eq!(
            id_in("https://cdn.discordapp.com/attachments/1/2/a.png"),
            None
        );
        assert_eq!(id_in("https://discord.com/stickers/../x.json"), None);
    }

    #[test]
    fn a_sticker_it_cannot_read_costs_only_itself() {
        let list = [
            serde_json::json!({"id": "1", "name": "Wave", "tags": "👋", "format_type": 1}),
            serde_json::json!({"name": "no id"}),
            serde_json::json!({"id": "3", "name": "Gone", "format_type": 3, "available": false}),
            serde_json::json!({"id": "4", "name": "New", "tags": "wave", "format_type": 99}),
        ];
        let read = readable(&list);
        let names: Vec<&str> = read.iter().map(|sticker| sticker.name.as_str()).collect();
        assert_eq!(names, ["Wave", "New"]);
        assert_eq!(emoji(&read[0].tags), "👋");
        assert_eq!(emoji(&read[1].tags), "");
    }
}
