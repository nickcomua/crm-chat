//! What a message's text carries besides its characters: Telegram's
//! formatting (bold, links, spoilers…), custom emoji (Premium's), and the
//! animation Telegram shows for a message that is one emoji.

use serde::{Deserialize, Serialize};
use tdlib_rs::enums::{self, MessageContent, TextEntityType};
use tdlib_rs::{functions, types};

use crate::stickers::sticker_mime;
use crate::{public_error, Client};

/// A run of a message's text that Telegram marks (`textEntity`). Offsets
/// and lengths count UTF-16 code units, as JavaScript strings do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub offset: i32,
    pub length: i32,
    #[serde(flatten)]
    pub kind: EntityKind,
}

/// What an entity makes of its run. Mentions, hashtags, e-mail addresses
/// and the like show as links; kinds the page has no use for are left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EntityKind {
    Bold,
    Italic,
    Underline,
    Strike,
    Spoiler,
    Code,
    Pre,
    Quote,
    /// A link in the text itself.
    Url,
    /// A link behind other text.
    #[serde(rename_all = "camelCase")]
    TextUrl {
        url: String,
    },
    /// @username, #hashtag, $cashtag, /command, an e-mail address or a
    /// phone number: shown as a link.
    Mention,
    #[serde(rename_all = "camelCase")]
    MentionName {
        user_id: String,
    },
    Email,
    Phone,
    /// A custom emoji (`getCustomEmojiStickers` has its sticker). Its run is
    /// the ordinary emoji to show without it.
    #[serde(rename_all = "camelCase")]
    CustomEmoji {
        id: String,
    },
}

/// Telegram's animation for a message that is one emoji
/// (`messageAnimatedEmoji`), shown big in place of the text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BigEmoji {
    pub file_id: i32,
    pub mime: String,
    pub width: i32,
    pub height: i32,
}

/// A custom emoji's sticker, for drawing it inline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEmoji {
    pub id: String,
    pub file_id: i32,
    pub mime: String,
    /// A still (WebP) for an animated one, when Telegram has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_file_id: Option<i32>,
    /// The ordinary emoji it stands for.
    pub emoji: String,
}

/// One entity as the page shows it, or None for kinds it does not.
fn entity(entity: &types::TextEntity) -> Option<Entity> {
    let kind = match &entity.r#type {
        TextEntityType::Bold => EntityKind::Bold,
        TextEntityType::Italic => EntityKind::Italic,
        TextEntityType::Underline => EntityKind::Underline,
        TextEntityType::Strikethrough => EntityKind::Strike,
        TextEntityType::Spoiler => EntityKind::Spoiler,
        TextEntityType::Code => EntityKind::Code,
        TextEntityType::Pre | TextEntityType::PreCode(_) => EntityKind::Pre,
        TextEntityType::BlockQuote | TextEntityType::ExpandableBlockQuote => EntityKind::Quote,
        TextEntityType::Url => EntityKind::Url,
        TextEntityType::TextUrl(link) => EntityKind::TextUrl {
            url: link.url.clone(),
        },
        TextEntityType::Mention
        | TextEntityType::Hashtag
        | TextEntityType::Cashtag
        | TextEntityType::BotCommand => EntityKind::Mention,
        TextEntityType::MentionName(name) => EntityKind::MentionName {
            user_id: name.user_id.to_string(),
        },
        TextEntityType::EmailAddress => EntityKind::Email,
        TextEntityType::PhoneNumber => EntityKind::Phone,
        TextEntityType::CustomEmoji(emoji) => EntityKind::CustomEmoji {
            id: emoji.custom_emoji_id.to_string(),
        },
        _ => return None,
    };
    (entity.length > 0).then_some(Entity {
        offset: entity.offset,
        length: entity.length,
        kind,
    })
}

/// The entities of a formatted text.
pub(crate) fn entities(text: &types::FormattedText) -> Vec<Entity> {
    text.entities.iter().filter_map(entity).collect()
}

/// The entities of a message's text, as `content_text` gives it: a text
/// message's, or a media message's caption when it has one.
pub(crate) fn content_entities(content: &MessageContent) -> Vec<Entity> {
    let caption = |caption: &types::FormattedText| {
        if caption.text.trim().is_empty() {
            Vec::new()
        } else {
            entities(caption)
        }
    };
    match content {
        MessageContent::MessageText(text) => entities(&text.text),
        MessageContent::MessagePhoto(photo) => caption(&photo.caption),
        MessageContent::MessageVideo(video) => caption(&video.caption),
        MessageContent::MessageAnimation(gif) => caption(&gif.caption),
        MessageContent::MessageAudio(audio) => caption(&audio.caption),
        MessageContent::MessageDocument(document) => caption(&document.caption),
        MessageContent::MessageVoiceNote(voice) => caption(&voice.caption),
        _ => Vec::new(),
    }
}

/// A text for a preview (the chat list, a reply's quote) with its spoilers
/// veiled, as Telegram's apps show them there: each of their characters as
/// '▒'.
pub(crate) fn veiled(text: &str, entities: &[Entity]) -> String {
    let spoilers: Vec<(i32, i32)> = entities
        .iter()
        .filter(|entity| entity.kind == EntityKind::Spoiler)
        .map(|entity| (entity.offset, entity.offset + entity.length))
        .collect();
    if spoilers.is_empty() {
        return text.to_owned();
    }
    let mut at = 0;
    text.chars()
        .map(|char| {
            let start = at;
            at += char.len_utf16() as i32;
            let hidden = spoilers
                .iter()
                .any(|&(from, to)| start >= from && start < to);
            if hidden && !char.is_whitespace() {
                '▒'
            } else {
                char
            }
        })
        .collect()
}

/// A message content's text for a preview, spoilers veiled.
pub(crate) fn preview_text(content: MessageContent) -> String {
    let entities = content_entities(&content);
    veiled(&crate::content_text(content), &entities)
}

/// Telegram's animation of a one-emoji message, when it has one.
pub(crate) fn big_emoji(content: &MessageContent) -> Option<BigEmoji> {
    let MessageContent::MessageAnimatedEmoji(animated) = content else {
        return None;
    };
    let sticker = animated.animated_emoji.sticker.as_ref()?;
    Some(BigEmoji {
        file_id: sticker.sticker.id,
        mime: sticker_mime(&sticker.format).to_owned(),
        width: animated.animated_emoji.sticker_width,
        height: animated.animated_emoji.sticker_height,
    })
}

/// A custom emoji from its sticker.
fn custom_emoji(sticker: types::Sticker) -> Option<CustomEmoji> {
    let enums::StickerFullType::CustomEmoji(full) = &sticker.full_type else {
        return None;
    };
    Some(CustomEmoji {
        id: full.custom_emoji_id.to_string(),
        file_id: sticker.sticker.id,
        mime: sticker_mime(&sticker.format).to_owned(),
        thumb_file_id: crate::stickers::still(sticker.thumbnail.as_ref()),
        emoji: sticker.emoji,
    })
}

/// A message's own formatted text: a text message's, or a caption.
pub(crate) fn formatted(content: &MessageContent) -> Option<&types::FormattedText> {
    match content {
        MessageContent::MessageText(text) => Some(&text.text),
        MessageContent::MessagePhoto(photo) => Some(&photo.caption),
        MessageContent::MessageVideo(video) => Some(&video.caption),
        MessageContent::MessageAnimation(gif) => Some(&gif.caption),
        MessageContent::MessageAudio(audio) => Some(&audio.caption),
        MessageContent::MessageDocument(document) => Some(&document.caption),
        MessageContent::MessageVoiceNote(voice) => Some(&voice.caption),
        _ => None,
    }
}

/// Puts an edited text's custom emoji back. Markdown has no mark for them,
/// so the composer has only their ordinary emoji: the first of those in
/// the new text gets the custom emoji the first had before, and so on.
pub(crate) fn keep_custom_emoji(
    edited: &mut types::FormattedText,
    original: &types::FormattedText,
) {
    let before: Vec<u16> = original.text.encode_utf16().collect();
    let custom: Vec<(Vec<u16>, i64)> = original
        .entities
        .iter()
        .filter_map(|entity| match &entity.r#type {
            TextEntityType::CustomEmoji(emoji) => {
                let start = usize::try_from(entity.offset).ok()?;
                let end = start + usize::try_from(entity.length).ok()?;
                Some((before.get(start..end)?.to_vec(), emoji.custom_emoji_id))
            }
            _ => None,
        })
        .collect();
    if custom.is_empty() {
        return;
    }
    let after: Vec<u16> = edited.text.encode_utf16().collect();
    let mut searched_to: std::collections::HashMap<Vec<u16>, usize> =
        std::collections::HashMap::new();
    for (emoji, id) in custom {
        let from = searched_to.get(&emoji).copied().unwrap_or(0);
        let Some(at) = after
            .get(from..)
            .and_then(|rest| rest.windows(emoji.len()).position(|window| window == emoji))
            .map(|found| from + found)
        else {
            continue;
        };
        searched_to.insert(emoji.clone(), at + emoji.len());
        edited.entities.push(types::TextEntity {
            offset: at as i32,
            length: emoji.len() as i32,
            r#type: TextEntityType::CustomEmoji(types::TextEntityTypeCustomEmoji {
                custom_emoji_id: id,
            }),
        });
    }
    edited.entities.sort_by_key(|entity| entity.offset);
}

/// A message's text as typed, with the markdown Telegram's desktop app
/// takes (`**bold**`, `__italic__`, `~~strike~~`, `||spoiler||`,
/// `` `code` ``, ```` ```pre``` ````, `[text](url)`) turned into formatting
/// by TDLib (`parseMarkdown`). Text it cannot parse goes as typed.
pub(crate) async fn typed(text: &str, client_id: i32) -> types::FormattedText {
    let plain = types::FormattedText {
        text: text.to_owned(),
        entities: Vec::new(),
    };
    match functions::parse_markdown(plain.clone(), client_id).await {
        Ok(enums::FormattedText::FormattedText(parsed)) if !parsed.text.trim().is_empty() => parsed,
        _ => plain,
    }
}

// Telegram answers at most this many custom emoji at once.
const CUSTOM_EMOJI_PER_CALL: usize = 200;

impl Client {
    /// The stickers of custom emoji, by their ids; unknown ids are left out.
    pub async fn custom_emoji(&self, id: &str, ids: &[String]) -> Result<Vec<CustomEmoji>, String> {
        let client_id = self.ready_client(id)?;
        let ids: Vec<i64> = ids.iter().filter_map(|id| id.parse().ok()).collect();
        let mut found = Vec::new();
        for chunk in ids.chunks(CUSTOM_EMOJI_PER_CALL) {
            let enums::Stickers::Stickers(stickers) =
                functions::get_custom_emoji_stickers(chunk.to_vec(), client_id)
                    .await
                    .map_err(public_error)?;
            found.extend(stickers.stickers.into_iter().filter_map(custom_emoji));
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_content(json: &str) -> MessageContent {
        serde_json::from_str(json).expect("content")
    }

    #[test]
    fn formatting_and_custom_emoji_are_kept_in_utf16_units() {
        let content = text_content(
            r#"{"@type":"messageText","text":{"@type":"formattedText","text":"bold 😀 link","entities":[
                {"@type":"textEntity","offset":0,"length":4,"type":{"@type":"textEntityTypeBold"}},
                {"@type":"textEntity","offset":5,"length":2,"type":{"@type":"textEntityTypeCustomEmoji","custom_emoji_id":"5368324170671202286"}},
                {"@type":"textEntity","offset":8,"length":4,"type":{"@type":"textEntityTypeTextUrl","url":"https://telegram.org"}},
                {"@type":"textEntity","offset":0,"length":3,"type":{"@type":"textEntityTypeMediaTimestamp","media_timestamp":3}}
            ]}}"#,
        );
        let found = content_entities(&content);
        assert_eq!(
            found,
            vec![
                Entity {
                    offset: 0,
                    length: 4,
                    kind: EntityKind::Bold
                },
                Entity {
                    offset: 5,
                    length: 2,
                    kind: EntityKind::CustomEmoji {
                        id: "5368324170671202286".into()
                    }
                },
                Entity {
                    offset: 8,
                    length: 4,
                    kind: EntityKind::TextUrl {
                        url: "https://telegram.org".into()
                    }
                },
            ]
        );
        assert_eq!(
            serde_json::to_value(&found[1]).expect("json"),
            serde_json::json!({"offset": 5, "length": 2, "type": "customEmoji", "id": "5368324170671202286"})
        );
        assert_eq!(
            serde_json::to_value(&found[0]).expect("json"),
            serde_json::json!({"offset": 0, "length": 4, "type": "bold"})
        );
    }

    #[test]
    fn an_edit_keeps_its_custom_emoji_in_order() {
        let custom = |offset, length, id| types::TextEntity {
            offset,
            length,
            r#type: TextEntityType::CustomEmoji(types::TextEntityTypeCustomEmoji {
                custom_emoji_id: id,
            }),
        };
        let original = types::FormattedText {
            text: "hi 😎 and 😎".into(),
            entities: vec![custom(3, 2, 1), custom(10, 2, 2)],
        };
        let mut edited = types::FormattedText {
            text: "yo 😎 ok 😎".into(),
            entities: vec![types::TextEntity {
                offset: 0,
                length: 2,
                r#type: TextEntityType::Bold,
            }],
        };
        keep_custom_emoji(&mut edited, &original);
        assert_eq!(
            edited
                .entities
                .iter()
                .map(|e| (e.offset, e.length))
                .collect::<Vec<_>>(),
            [(0, 2), (3, 2), (9, 2)]
        );
        assert_eq!(edited.entities[2], custom(9, 2, 2));
    }

    #[test]
    fn previews_veil_spoilers() {
        let spoiler = |offset, length| Entity {
            offset,
            length,
            kind: EntityKind::Spoiler,
        };
        assert_eq!(veiled("ab secret 😀 x", &[spoiler(3, 9)]), "ab ▒▒▒▒▒▒ ▒ x");
        assert_eq!(veiled("plain", &[]), "plain");
    }

    #[test]
    fn a_one_emoji_message_has_telegrams_animation() {
        let content = text_content(
            r#"{"@type":"messageAnimatedEmoji","emoji":"👍","animated_emoji":{"@type":"animatedEmoji",
                "sticker_width":512,"sticker_height":512,"fitzpatrick_type":0,"is_regular_emoji":true,
                "sticker":{"@type":"sticker","id":"1","set_id":"2","width":512,"height":512,"emoji":"👍",
                    "format":{"@type":"stickerFormatTgs"},
                    "full_type":{"@type":"stickerFullTypeRegular"},
                    "sticker":{"@type":"file","id":77,"size":0,"expected_size":0,
                        "local":{"@type":"localFile","path":"","can_be_downloaded":true,"can_be_deleted":false,"is_downloading_active":false,"is_downloading_completed":false,"download_offset":0,"downloaded_prefix_size":0,"downloaded_size":0},
                        "remote":{"@type":"remoteFile","id":"","unique_id":"","is_uploading_active":false,"is_uploading_completed":true,"uploaded_size":0}}}}}"#,
        );
        assert_eq!(
            big_emoji(&content),
            Some(BigEmoji {
                file_id: 77,
                mime: "application/x-tgsticker".into(),
                width: 512,
                height: 512
            })
        );
        assert_eq!(crate::content_text(content), "👍");
    }
}
