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

/// What was chosen for a link's card, as TDLib takes it.
pub(crate) fn options_of(choice: &LinkCard) -> types::LinkPreviewOptions {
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
        match functions::get_link_preview(typed, Some(options_of(choice)), client_id).await {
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
