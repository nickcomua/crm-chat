//! What this account does in a chat beyond sending to it (`api::chats` names
//! the calls). Every call here is one tap of the person's.

use std::collections::HashSet;

use crate::api::{chats as api, stickers};
use crate::client::{offline_threading_id, Origin};
use crate::model::Message;
use crate::{Client, Error};

/// How far back an older message is looked for: so many pages of so many.
const LOOK_BACK: (usize, u32) = (3, 50);

/// A language as the web client names it to Instagram: the region in
/// capitals behind an underscore. English gets one, as browsers have it,
/// and as the page falls back to: `en` alone was answered with an error.
fn dialect(language: &str) -> String {
    if language.eq_ignore_ascii_case("en") {
        return "en_US".to_owned();
    }
    match language.split_once(['-', '_']) {
        Some((language, region)) => {
            format!("{}_{}", language.to_lowercase(), region.to_uppercase())
        }
        None => language.to_lowercase(),
    }
}

#[cfg(test)]
#[test]
fn a_dialect_is_written_as_the_page_does() {
    assert_eq!(dialect("en"), "en_US");
    assert_eq!(dialect("en-GB"), "en_GB");
    assert_eq!(dialect("uk"), "uk");
    assert_eq!(dialect("pt-br"), "pt_BR");
    assert_eq!(dialect("en_US"), "en_US");
}

impl Client {
    /// Pins a message for everyone in the chat, or takes its pin off. With
    /// `replace` the oldest pin goes for it.
    pub async fn pin_message(
        &self,
        chat_id: &str,
        message_id: &str,
        pinned: bool,
        replace: bool,
    ) -> Result<(), Error> {
        let operation = if pinned {
            api::PIN_MESSAGE
        } else {
            api::UNPIN_MESSAGE
        };
        let _: serde_json::Value = self
            .graphql(
                operation,
                &api::PinMessageVariables {
                    thread_fbid: chat_id,
                    message_id,
                    should_replace_oldest_pin: pinned.then_some(replace),
                },
            )
            .await?;
        Ok(())
    }

    /// Sends the photo or video of `message` on; answers the new message.
    pub(crate) async fn forward_media(
        &self,
        chat_id: &str,
        file: &str,
        message: &str,
        from: Origin<'_>,
    ) -> Result<String, Error> {
        let asked = api::ForwardMediaVariables {
            attachment_fbid: file,
            forwarded_from_thread_id: from.thread,
            forwarded_from_thread_item_id: message,
            is_forwarded_from_own_message: from.own,
            offline_threading_id: &offline_threading_id(),
            recipient_users: None,
            thread_id: chat_id,
        };
        let data: api::ForwardMediaData = self.graphql(api::FORWARD_MEDIA, &asked).await?;
        let sent = data.xig_direct_media_send_with_slide_messaging_response;
        let sent = sent.ok_or_else(|| Error::Protocol("Instagram did not send it on".into()))?;
        Ok(sent.message_id)
    }

    /// A message's text in another language (`en`, `pt-BR`).
    pub async fn translate(
        &self,
        message_id: &str,
        text: &str,
        language: &str,
    ) -> Result<String, Error> {
        let data: api::TranslateData = self
            .graphql(
                api::TRANSLATE,
                &api::TranslateVariables {
                    content: text,
                    message_id,
                    target_dialect_code: &dialect(language),
                },
            )
            .await?;
        let answers = data.igd_detect_and_translate_text_content_query;
        let answer = answers.into_iter().flatten().flatten().next();
        let answer = answer.ok_or_else(|| Error::Protocol("no translation came".into()))?;
        diag!(
            "a translation's answer: code {:?}, a text {}, the same {}",
            answer.error_code,
            answer.translated_text.is_some(),
            answer.translated_text.as_deref() == Some(text)
        );
        match (answer.error_code, answer.translated_text) {
            (Some(api::NOTHING_TO_TRANSLATE), _) => Ok(text.to_owned()),
            (_, Some(translated)) => Ok(translated),
            (code, None) => Err(Error::Protocol(format!(
                "Instagram could not translate this message ({})",
                code.unwrap_or_default()
            ))),
        }
    }

    /// The sticker panel's sections, as the composer loads them.
    pub(crate) async fn sticker_tray(&self) -> Result<Vec<stickers::Section>, Error> {
        let data: stickers::TrayData = self
            .graphql(
                stickers::TRAY,
                &stickers::TrayVariables { search_query: "" },
            )
            .await?;
        let tray = data.xig_igd_stickers_query;
        let tray = tray.ok_or_else(|| Error::Protocol("Instagram sent no stickers".into()))?;
        let sections = tray.sections.edges.into_iter();
        Ok(sections.filter_map(|edge| edge.node).collect())
    }

    /// The GIFs the panel finds for these words; for none, those in fashion.
    pub(crate) async fn find_gifs(&self, words: &str) -> Result<Vec<stickers::Gif>, Error> {
        let asked = stickers::GifVariables {
            search_query: words,
        };
        let data: stickers::GifData = self.graphql(stickers::GIFS, &asked).await?;
        let tray = data.xig_igd_stickers_query;
        let tray = tray.ok_or_else(|| Error::Protocol("Instagram sent no GIFs".into()))?;
        let sections = tray.sections.edges.into_iter();
        let stickers = sections.filter_map(|edge| edge.node?.stickers);
        let gifs = stickers.flat_map(|stickers| stickers.edges);
        Ok(gifs.filter_map(|edge| edge.node).collect())
    }

    /// Sends one of them by its id; answers the message's.
    pub(crate) async fn send_gif(
        &self,
        chat_id: &str,
        gif: &str,
        reply_to: Option<&str>,
    ) -> Result<String, Error> {
        let otid = offline_threading_id();
        let sent = stickers::SendGifVariables {
            data: stickers::GifToSend {
                is_random: false,
                is_sticker: false,
                reply_to_message_id: reply_to,
                sticker_id: gif,
            },
            send_data: stickers::SendGifData {
                common: stickers::SendData {
                    thread_id: chat_id,
                    offline_threading_id: &otid,
                    reply_to_message_id: reply_to,
                    recipient_users: None,
                    forwarded_from_thread_id: None,
                    is_forwarded_from_own_message: None,
                },
                send_attribution: "thread_view",
            },
        };
        let data: stickers::SentGifData = self.graphql(stickers::SEND_GIF, &sent).await?;
        Ok(data.direct_animated_media_send.message_id)
    }

    /// Sends one of the panel's stickers by its id; answers the message's.
    pub(crate) async fn send_sticker(
        &self,
        chat_id: &str,
        sticker: &str,
        reply_to: Option<&str>,
    ) -> Result<String, Error> {
        let otid = offline_threading_id();
        let data: stickers::SentData = self
            .graphql(
                stickers::SEND,
                &stickers::SendVariables {
                    data: stickers::StickerData {
                        ig_thread_igid: chat_id,
                        offline_threading_id: &otid,
                        sticker_id: sticker,
                    },
                    send_data: stickers::StickerSendData {
                        offline_threading_id: &otid,
                        reply_to_message_id: reply_to,
                        thread_id: chat_id,
                    },
                },
            )
            .await?;
        Ok(data
            .direct_store_sticker_send_with_slide_response
            .message_id)
    }

    /// These messages of a chat, as far as they are among its newer ones.
    pub(crate) async fn find_messages(
        &self,
        chat_id: &str,
        ids: &[String],
    ) -> Result<Vec<Message>, Error> {
        let (pages, size) = LOOK_BACK;
        let mut missing: HashSet<&String> = ids.iter().collect();
        let mut found = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..=pages {
            if missing.is_empty() {
                break;
            }
            let page = self.history(chat_id, cursor.as_deref(), size).await?;
            for message in page.messages {
                if missing.remove(&message.id) {
                    found.push(message);
                }
            }
            cursor = page.cursor;
            if cursor.is_none() {
                break;
            }
        }
        Ok(found)
    }
}
