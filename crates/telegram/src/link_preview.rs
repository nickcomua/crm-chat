//! A text message's link preview (TDLib's `linkPreview`), as the page's
//! card. Its pictures and media are ordinary TDLib files.

use tdlib_rs::enums::{self, LinkPreviewType as Type, MessageContent};
use tdlib_rs::{functions, types};

use crate::media;
use crate::{public_error, Client};
use crm_chat_core::{LinkCard, LinkPreview, Media};

/// The preview of a text message's link, when Telegram made one.
pub fn link_preview_of(content: &MessageContent) -> Option<LinkPreview> {
    let MessageContent::MessageText(text) = content else {
        return None;
    };
    text.link_preview.as_ref().map(link_preview)
}

/// What was chosen for the card of `text`'s link, as TDLib takes it. A size
/// is only heeded for a link that is named: the first of the text, when the
/// choice names none.
pub(crate) async fn options_for(
    choice: &LinkCard,
    text: &types::FormattedText,
    client_id: i32,
) -> types::LinkPreviewOptions {
    let mut options = options_of(choice);
    if options.url.is_empty() && choice.large.is_some() {
        let mut entities = text.entities.clone();
        // Offline: the links written as they are, which the text comes without.
        if let Ok(enums::TextEntities::TextEntities(found)) =
            functions::get_text_entities(text.text.clone(), client_id).await
        {
            entities.extend(found.entities);
        }
        options.url = first_link(&text.text, &entities).unwrap_or_default();
    }
    options
}

fn first_link(text: &str, entities: &[types::TextEntity]) -> Option<String> {
    use enums::TextEntityType as Kind;
    let units: Vec<u16> = text.encode_utf16().collect();
    let first = entities
        .iter()
        .filter(|entity| matches!(entity.r#type, Kind::Url | Kind::TextUrl(_)))
        .min_by_key(|entity| entity.offset)?;
    if let Kind::TextUrl(link) = &first.r#type {
        return Some(link.url.clone());
    }
    let start = usize::try_from(first.offset).ok()?;
    let end = start + usize::try_from(first.length).ok()?;
    units.get(start..end).map(String::from_utf16_lossy)
}

fn options_of(choice: &LinkCard) -> types::LinkPreviewOptions {
    types::LinkPreviewOptions {
        is_disabled: choice.off,
        url: choice.url.clone(),
        force_small_media: choice.large == Some(false),
        force_large_media: choice.large == Some(true),
        show_above_text: choice.above,
    }
}

impl Client {
    /// The card a text would get when sent now, made as `choice` says.
    pub async fn link_card(
        &self,
        id: &str,
        _chat_id: &str,
        text: &str,
        choice: &LinkCard,
    ) -> Result<Option<LinkPreview>, String> {
        let client_id = self.ready_client(id)?;
        if choice.off || text.trim().is_empty() {
            return Ok(None);
        }
        let typed = crate::rich::typed(text.trim(), client_id).await;
        let options = options_for(choice, &typed, client_id).await;
        match functions::get_link_preview(typed, Some(options), client_id).await {
            Ok(enums::LinkPreview::LinkPreview(preview)) => Ok(Some(link_preview(&preview))),
            Err(error) if error.code == 404 => Ok(None),
            Err(error) => Err(public_error(error)),
        }
    }
}

fn link_preview(preview: &types::LinkPreview) -> LinkPreview {
    LinkPreview {
        url: preview.url.clone(),
        display_url: preview.display_url.clone(),
        site: preview.site_name.clone(),
        title: preview.title.clone(),
        description: preview.description.text.clone(),
        author: preview.author.clone(),
        media: preview_media(&preview.r#type),
        large: preview.has_large_media && preview.show_large_media,
        resizable: preview.has_large_media,
        media_above: preview.show_media_above_description,
        above_text: preview.show_above_text,
        article: preview.instant_view_version != 0,
    }
}

/// The files a preview carries. Players (YouTube, Spotify) show their
/// thumbnail; the link itself opens the site.
fn preview_media(kind: &Type) -> Vec<Media> {
    let none = types::FormattedText::default();
    let photo = |photo: &types::Photo| media::photo(photo, &none);
    let chat_photo = |photo: &Option<types::ChatPhoto>| {
        photo.as_ref().and_then(|photo| {
            media::photo(
                &types::Photo {
                    has_stickers: false,
                    minithumbnail: photo.minithumbnail.clone(),
                    sizes: photo.sizes.clone(),
                },
                &none,
            )
        })
    };
    let one = |media: Option<Media>| media.into_iter().collect();
    match kind {
        Type::Album(album) => album
            .media
            .iter()
            .filter_map(|item| match item {
                enums::LinkPreviewAlbumMedia::Photo(item) => photo(&item.photo),
                enums::LinkPreviewAlbumMedia::Video(item) => Some(media::video(&item.video, &none)),
            })
            .collect(),
        Type::Animation(item) => one(Some(media::animation(&item.animation, &none))),
        Type::App(item) => one(photo(&item.photo)),
        Type::Article(item) => one(item.photo.as_ref().and_then(photo)),
        Type::Audio(item) => one(Some(media::audio(&item.audio, &none))),
        Type::Document(item) => one(Some(media::document(&item.document, &none))),
        Type::EmbeddedAnimationPlayer(item) => one(item.thumbnail.as_ref().and_then(photo)),
        Type::EmbeddedAudioPlayer(item) => one(item.thumbnail.as_ref().and_then(photo)),
        Type::EmbeddedVideoPlayer(item) => one(item.thumbnail.as_ref().and_then(photo)),
        Type::Photo(item) => one(photo(&item.photo)),
        Type::Sticker(item) => one(Some(media::sticker(&item.sticker))),
        Type::Video(item) => one(Some(media::video(&item.video, &none))),
        Type::VideoNote(item) => one(Some(media::video_note(&item.video_note))),
        Type::VoiceNote(item) => one(Some(media::voice(&item.voice_note, &none))),
        Type::Chat(item) => one(chat_photo(&item.photo)),
        Type::User(item) => one(chat_photo(&item.photo)),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cards_link_is_the_first_of_the_text() {
        let entity = |offset, length, kind| types::TextEntity {
            offset,
            length,
            r#type: kind,
        };
        let url = enums::TextEntityType::Url;
        // The emoji counts as two.
        let text = "🎉 see a.example and b.example";
        let plain = [entity(21, 9, url.clone()), entity(7, 9, url.clone())];
        assert_eq!(first_link(text, &plain).as_deref(), Some("a.example"));
        let named = enums::TextEntityType::TextUrl(types::TextEntityTypeTextUrl {
            url: "https://c.example".into(),
        });
        let with_named = [entity(7, 9, url), entity(3, 3, named)];
        assert_eq!(
            first_link(text, &with_named).as_deref(),
            Some("https://c.example")
        );
        assert_eq!(
            first_link(text, &[entity(0, 2, enums::TextEntityType::Bold)]),
            None
        );
    }
}
