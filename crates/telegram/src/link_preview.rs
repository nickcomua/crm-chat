//! A text message's link preview (TDLib's `linkPreview`), as the page's
//! card. Its pictures and media are ordinary TDLib files.

use tdlib_rs::enums::{self, LinkPreviewType as Type, MessageContent};
use tdlib_rs::types;

use crate::media;
use crm_chat_core::{LinkPreview, Media};

/// The preview of a text message's link, when Telegram made one.
pub fn link_preview_of(content: &MessageContent) -> Option<LinkPreview> {
    let MessageContent::MessageText(text) = content else {
        return None;
    };
    text.link_preview.as_ref().map(link_preview)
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
        article: false,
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
