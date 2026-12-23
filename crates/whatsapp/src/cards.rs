//! Link cards. In WhatsApp the sender's app makes a link's card: it asks the
//! page for its title, description and picture, and sends them within the
//! text message; the other side asks nobody. So the site sees this device's
//! address when a link is written here, as with WhatsApp's own apps, and
//! never when one is received.
//!
//! A card is made for the first link of a text unless the person left it
//! out (`SendOptions::link`). A page that does not answer in [`PAGE_WAIT`],
//! or is no page of the open internet, has none, and the text goes without.
//!
//! What a business's advertisement adds to a message
//! (`externalAdReply`) is no card and is not shown.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use crm_chat_chrome_net::wreq;
use crm_chat_core::{self as core, LinkCard, LinkPreview};
use crm_chat_network::Recent;
use futures_util::StreamExt as _;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader};
use url::{Host, Url};
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::wacore::download::{Downloadable, MediaType};
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::model::{Card, CardPicture};
use crate::page::{local, Accounts};
use crate::{codec, io_error, wa_error, DownloadLimits, Error, WhatsApp};

/// File numbers of cards' pictures are kept under `card:<chat>` and the
/// message's id.
pub(crate) const CARD: &str = "card:";

/// How long a page and its picture may take.
const PAGE_WAIT: Duration = Duration::from_secs(5);
/// How long a card is good for: typing asks, then sending.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// How much of a page is read: its tags are at the top.
const PAGE_BYTES: usize = 1024 * 1024;
const PICTURE_BYTES: usize = 8 * 1024 * 1024;
const PICTURE_SIDE: u32 = 12_000;
const REDIRECTS: usize = 5;
/// The longest side of the picture within the message, and of the one
/// uploaded beside it.
const SMALL: u32 = 140;
const BIG: u32 = 1_000;
/// A picture at least this wide goes over the whole card.
const LARGE: u32 = 300;

/// A page's card, as it is sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Made {
    title: String,
    description: String,
    site: String,
    picture: Option<Picture>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Picture {
    small: Vec<u8>,
    big: Vec<u8>,
    width: u32,
    height: u32,
}

/// The cards made lately, by link; `None` for a page without one.
pub(crate) type Cards = Recent<Option<Made>>;

pub(crate) fn cards() -> Cards {
    Recent::new(FRESH)
}

/// The links of a text, as they are written in it.
fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split(|char: char| char.is_whitespace() || "<>\"".contains(char))
        .filter_map(|word| {
            let at = word.find("https://").or_else(|| word.find("http://"))?;
            let link = word[at..].trim_end_matches(['.', ',', '!', '?', ';', ':', '*', '_', '~']);
            // A bracket that opened before the link closes after it.
            let link = match link.strip_suffix(')') {
                Some(inner) if !inner.contains('(') => inner,
                _ => link,
            };
            Url::parse(link).is_ok().then_some(link)
        })
}

/// The link of `text` that gets a card: the chosen one, or the first.
fn chosen<'a>(text: &'a str, choice: Option<&'a LinkCard>) -> Option<&'a str> {
    match choice {
        Some(choice) if choice.off => None,
        Some(choice) if !choice.url.is_empty() => {
            links(text).find(|link| *link == choice.url.as_str())
        }
        _ => links(text).next(),
    }
}

/// Whether this is a page of the open internet: nothing in the person's own
/// network is asked for a card.
fn open(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && match url.host() {
            Some(Host::Domain(name)) => {
                let name = name.trim_end_matches('.');
                name.contains('.')
                    && ![".local", ".localhost", ".internal", ".lan", ".home.arpa"]
                        .iter()
                        .any(|end| name.ends_with(end))
            }
            _ => false,
        }
}

fn http() -> Option<&'static wreq::Client> {
    static CLIENT: OnceLock<Option<wreq::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            crm_chat_chrome_net::current_client_builder()
                // Followed here, so that every step is looked at.
                .redirect(wreq::redirect::Policy::none())
                .connect_timeout(PAGE_WAIT)
                .build()
                .ok()
        })
        .as_ref()
}

/// What is at `url`, up to `most` bytes: where it was in the end, its type
/// and its bytes. `whole`: more than `most` is nothing.
async fn fetch(url: Url, accept: &str, most: usize, whole: bool) -> Option<(Url, String, Vec<u8>)> {
    let mut url = url;
    for _ in 0..=REDIRECTS {
        if !open(&url) {
            return None;
        }
        let response = http()?
            .get(url.as_str())
            .header("accept", accept)
            .header("accept-language", "en")
            .send()
            .await
            .ok()?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned()
        };
        if response.status().is_redirection() {
            url = url.join(&header("location")).ok()?;
            continue;
        }
        if !response.status().is_success() {
            return None;
        }
        let kind = header("content-type").to_ascii_lowercase();
        let mut bytes = Vec::new();
        let mut pieces = Box::pin(response.bytes_stream());
        while let Some(piece) = pieces.next().await {
            bytes.extend_from_slice(&piece.ok()?);
            if bytes.len() > most {
                if whole {
                    return None;
                }
                bytes.truncate(most);
                break;
            }
        }
        return Some((url, kind, bytes));
    }
    None
}

/// Asks a page for its card.
async fn made(link: &str) -> Option<Made> {
    let url = Url::parse(link).ok()?;
    let (url, kind, bytes) = fetch(url, "text/html,*/*;q=0.8", PAGE_BYTES, false).await?;
    if !kind.is_empty() && !kind.contains("html") {
        return None;
    }
    let (mut card, picture) = read(&String::from_utf8_lossy(&bytes));
    if card.title.is_empty() {
        return None;
    }
    if card.site.is_empty() {
        card.site = site(&url);
    }
    if let Some(picture) = picture.and_then(|picture| url.join(&picture).ok()) {
        if let Some((_, _, bytes)) = fetch(picture, "image/*", PICTURE_BYTES, true).await {
            card.picture = tokio::task::spawn_blocking(move || drawn(&bytes))
                .await
                .ok()
                .flatten();
        }
    }
    Some(card)
}

/// A page's own words for its card, and where its picture is.
fn read(html: &str) -> (Made, Option<String>) {
    let first = |names: &[&str]| names.iter().find_map(|name| meta(html, name));
    let title = first(&["og:title", "twitter:title"]).or_else(|| {
        let after = &html[html.find("<title")?..];
        let after = &after[after.find('>')? + 1..];
        Some(unescape(&after[..after.find("</title")?]))
    });
    let card = Made {
        title: line(&title.unwrap_or_default(), 300),
        description: line(
            &first(&["og:description", "twitter:description", "description"]).unwrap_or_default(),
            500,
        ),
        site: line(&first(&["og:site_name"]).unwrap_or_default(), 100),
        picture: None,
    };
    let picture = first(&["og:image", "og:image:url", "twitter:image"]);
    (card, picture.filter(|url| !url.is_empty()))
}

/// One line of at most `most` characters.
fn line(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(most).collect()
}

fn meta(html: &str, name: &str) -> Option<String> {
    let mut rest = html;
    while let Some(at) = rest.find("<meta") {
        rest = &rest[at + 5..];
        let tag = &rest[..rest.find('>')?];
        let is = attribute(tag, "property").or_else(|| attribute(tag, "name"));
        if is.is_some_and(|is| is.eq_ignore_ascii_case(name)) {
            if let Some(content) = attribute(tag, "content").filter(|text| !text.is_empty()) {
                return Some(content);
            }
        }
    }
    None
}

/// A tag's attribute, with its quotes or without.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        // A whole attribute name, not another's end.
        let starts = rest[..at].ends_with(|char: char| char.is_whitespace());
        rest = &rest[at + name.len()..];
        let Some(value) = rest.trim_start().strip_prefix('=').filter(|_| starts) else {
            continue;
        };
        let value = value.trim_start();
        let value = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let value = &value[1..];
                &value[..value.find(quote)?]
            }
            _ => value.split(char::is_whitespace).next()?,
        };
        return Some(unescape(value));
    }
    None
}

/// HTML's character references: the common names, and any by number.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|byte| byte == b';');
        let char = end.and_then(|end| match &rest[1..end] {
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "hellip" => Some('…'),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "rdquo" => Some('”'),
            "ldquo" => Some('“'),
            number => {
                let number = number.strip_prefix('#')?;
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        match (char, end) {
            (Some(char), Some(end)) => {
                out.push(char);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A picture in the two sizes a card has it in.
fn drawn(bytes: &[u8]) -> Option<Picture> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(PICTURE_SIDE);
    limits.max_image_height = Some(PICTURE_SIDE);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let picture = reader.decode().ok()?;
    let big = within(&picture, BIG);
    let small = within(&big, SMALL);
    Some(Picture {
        small: jpeg(&small)?,
        width: big.width(),
        height: big.height(),
        big: jpeg(&big)?,
    })
}

fn within(picture: &DynamicImage, side: u32) -> DynamicImage {
    if picture.width() <= side && picture.height() <= side {
        return picture.clone();
    }
    picture.resize(side, side, FilterType::Triangle)
}

/// As a JPEG, what was see-through white.
fn jpeg(picture: &DynamicImage) -> Option<Vec<u8>> {
    let mut flat = picture.to_rgba8();
    for pixel in flat.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        let over = |colour: u8| {
            let mixed = u32::from(colour) * u32::from(alpha) + 255 * (255 - u32::from(alpha));
            u8::try_from(mixed / 255).unwrap_or(u8::MAX)
        };
        pixel.0 = [over(red), over(green), over(blue), 255];
    }
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(flat)
        .into_rgb8()
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Jpeg)
        .ok()?;
    Some(out)
}

/// The site of a link as a person says it.
fn site(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

/// The card a message came with.
pub(crate) fn of(message: &wa::Message) -> Option<Card> {
    let text = message
        .get_base_message()
        .extended_text_message
        .as_option()?;
    let url = text.matched_text.clone().filter(|url| !url.is_empty())?;
    let title = text.title.clone().unwrap_or_default();
    let description = text.description.clone().unwrap_or_default();
    let small = text.jpeg_thumbnail.clone().filter(|jpeg| !jpeg.is_empty());
    let fetched = text.thumbnail_direct_path.is_some();
    if title.is_empty() && description.is_empty() && small.is_none() {
        return None;
    }
    let picture = (fetched || small.is_some()).then(|| {
        let size = small
            .as_deref()
            .and_then(|jpeg| imagesize::blob_size(jpeg).ok());
        let side = |told: Option<u32>, own: Option<usize>| {
            told.filter(|side| fetched && *side > 0)
                .or_else(|| own.and_then(|side| u32::try_from(side).ok()))
                .unwrap_or(0)
        };
        CardPicture {
            width: side(text.thumbnail_width, size.map(|size| size.width)),
            height: side(text.thumbnail_height, size.map(|size| size.height)),
            thumbnail: small,
        }
    });
    Some(Card {
        url,
        title,
        description,
        picture,
    })
}

/// A card as the page draws it; `file` is its picture's number.
pub(crate) fn shown(card: &Card, file: Option<i32>) -> LinkPreview {
    let url = if card.url.contains("://") {
        card.url.clone()
    } else {
        format!("https://{}", card.url)
    };
    let media = card.picture.as_ref().zip(file).map(|(picture, file_id)| {
        let side = |side: u32| i32::try_from(side).unwrap_or(0);
        core::Media {
            kind: core::MediaKind::Photo,
            file_id,
            thumb_file_id: None,
            mini: picture.thumbnail.as_deref().map(crate::page::base64_encode),
            width: side(picture.width),
            height: side(picture.height),
            duration: 0,
            name: String::new(),
            mime: "image/jpeg".into(),
            size: 0,
            caption: String::new(),
            secret: false,
            spoiler: false,
            destruct: None,
            kept: false,
            waveform: Vec::new(),
            destroyed: false,
            set_id: None,
            listened: false,
        }
    });
    LinkPreview {
        display_url: url
            .split_once("://")
            .map_or("", |(_, rest)| rest)
            .trim_end_matches('/')
            .to_owned(),
        site: Url::parse(&url).map(|url| site(&url)).unwrap_or_default(),
        title: card.title.clone(),
        description: card.description.clone(),
        large: card
            .picture
            .as_ref()
            .is_some_and(|picture| picture.width >= LARGE),
        media: media.into_iter().collect(),
        url,
        ..LinkPreview::default()
    }
}

/// The uploaded picture of a received card.
struct Uploaded<'a>(&'a wa::message::ExtendedTextMessage);

impl Downloadable for Uploaded<'_> {
    fn direct_path(&self) -> Option<&str> {
        self.0.thumbnail_direct_path.as_deref()
    }
    fn media_key(&self) -> Option<&[u8]> {
        self.0.media_key.as_deref()
    }
    fn file_enc_sha256(&self) -> Option<&[u8]> {
        self.0.thumbnail_enc_sha256.as_deref()
    }
    fn file_sha256(&self) -> Option<&[u8]> {
        self.0.thumbnail_sha256.as_deref()
    }
    fn file_length(&self) -> Option<u64> {
        None
    }
    fn app_info(&self) -> MediaType {
        MediaType::LinkThumbnail
    }
}

impl WhatsApp {
    /// The card of a link, asked for now unless it was lately.
    async fn card_of(&self, link: &str) -> Option<Made> {
        if let Some(known) = self.inner.cards.get(link) {
            return known;
        }
        // Not kept when it took too long: it may answer the next time.
        let found = tokio::time::timeout(PAGE_WAIT, made(link)).await.ok()?;
        self.inner.cards.keep(link, found.clone());
        found
    }

    /// The card a text would be sent with.
    pub(crate) async fn card_before(&self, text: &str, choice: &LinkCard) -> Option<LinkPreview> {
        let link = chosen(text, Some(choice))?;
        let made = self.card_of(link).await?;
        let mut card = shown(
            &Card {
                url: link.to_owned(),
                title: made.title,
                description: made.description,
                picture: None,
            },
            None,
        );
        card.site = made.site;
        Some(card)
    }

    /// Puts the card of its link on a text message, its picture uploaded
    /// before; answers the id the message then goes under.
    pub(crate) async fn put_card(
        &self,
        chat_id: &str,
        message: &mut wa::Message,
        choice: Option<&LinkCard>,
    ) -> Option<whatsapp_rust::prelude::MessageId> {
        let text = crate::content::text_of(message);
        let link = chosen(&text, choice)?;
        // Without a connection the text waits, and does not wait for a page.
        if !self
            .inner
            .client()
            .is_ok_and(|client| client.is_logged_in())
        {
            return None;
        }
        let made = self.card_of(link).await?;
        if message.extended_text_message.is_unset() {
            message.conversation = None;
            let mut words = wa::message::ExtendedTextMessage::default();
            words.text = Some(text.clone());
            message.extended_text_message = MessageField::some(words);
        }
        let mut uploaded = None;
        // A channel's files go up unencrypted, by a way of their own.
        let picture = made.picture.as_ref();
        if let Some(picture) = picture.filter(|_| !crate::channels::is(chat_id)) {
            let sent = self.upload(chat_id, picture.big.clone(), MediaType::LinkThumbnail);
            match sent.await {
                Ok(sent) => uploaded = Some(sent),
                Err(error) => log::warn!("whatsapp: a card goes with its small picture: {error}"),
            }
        }
        let words = message.extended_text_message.as_option_mut()?;
        words.matched_text = Some(link.to_owned());
        words.title = Some(made.title);
        words.description = Some(made.description).filter(|text| !text.is_empty());
        let picture = made.picture?;
        words.jpeg_thumbnail = Some(picture.small);
        let (id, upload) = uploaded?;
        words.thumbnail_direct_path = Some(upload.direct_path);
        words.thumbnail_sha256 = Some(upload.file_sha256.to_vec());
        words.thumbnail_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
        words.media_key = Some(upload.media_key.to_vec());
        words.media_key_timestamp = Some(upload.media_key_timestamp);
        words.thumbnail_width = Some(picture.width);
        words.thumbnail_height = Some(picture.height);
        Some(id)
    }

    /// The picture of a message's card on this device: the uploaded one, or
    /// the small one within the message.
    async fn card_picture(
        &self,
        chat_id: &str,
        message_id: &str,
        dir: &Path,
    ) -> Result<PathBuf, Error> {
        let path = dir.join(format!("card-{}.jpg", crate::safe_name(message_id)));
        let lock = self.inner.download_lock(&path);
        let _writing = lock.lock().await;
        if path.exists() {
            return Ok(path);
        }
        let row = self.message_row(chat_id, message_id)?;
        let message = codec::message_decode(&row.body).map_err(wa_error)?;
        let text = message
            .get_base_message()
            .extended_text_message
            .as_option()
            .ok_or(Error::NoMedia)?;
        let mut bytes = None;
        if text.thumbnail_direct_path.is_some() {
            let client = self.ready_client().await?;
            let uploaded = Uploaded(text);
            let coming: std::pin::Pin<Box<dyn std::future::Future<Output = _> + Send + '_>> =
                Box::pin(client.download(&uploaded, DownloadLimits::default()));
            match coming.await {
                Ok(found) => bytes = Some(found),
                Err(error) => log::warn!("whatsapp: a card's picture did not come: {error}"),
            }
        }
        // WhatsApp drops uploads after some weeks; the small one stays.
        let bytes = match bytes {
            Some(bytes) => bytes,
            None => text
                .jpeg_thumbnail
                .as_ref()
                .map(|jpeg| jpeg.to_vec())
                .ok_or(Error::NoMedia)?,
        };
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|error| io_error(dir, error))?;
        let partial = path.with_extension("part");
        tokio::fs::write(&partial, bytes)
            .await
            .map_err(|error| io_error(&partial, error))?;
        tokio::fs::rename(&partial, &path)
            .await
            .map_err(|error| io_error(&path, error))?;
        Ok(path)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl crm_chat_network::LinkCards for Accounts {
    async fn link_card(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        choice: &LinkCard,
    ) -> crm_chat_network::Result<Option<LinkPreview>> {
        Ok(Accounts::link_card(self, id, chat_id, text, choice).await?)
    }
}

impl Accounts {
    pub async fn link_card(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        choice: &LinkCard,
    ) -> Result<Option<LinkPreview>, String> {
        let live = self.live(id).await?;
        local(id, chat_id)?;
        Ok(live.whatsapp.card_before(text, choice).await)
    }

    pub(crate) async fn card_path(
        &self,
        id: &str,
        chat: &str,
        message: &str,
        dir: &Path,
    ) -> Result<String, String> {
        let live = self.live(id).await?;
        let path = live.whatsapp.card_picture(chat, message, dir).await;
        path.map(|path| path.to_string_lossy().into_owned())
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::proto_helpers::MessageBuilderExt;

    #[test]
    fn the_first_link_gets_the_card_unless_it_is_left_out() {
        let text = "see (https://example.org/a), or *https://example.org/b*.";
        assert_eq!(chosen(text, None), Some("https://example.org/a"));
        let mut choice = LinkCard {
            url: "https://example.org/b".into(),
            ..LinkCard::default()
        };
        assert_eq!(chosen(text, Some(&choice)), Some("https://example.org/b"));
        choice.off = true;
        assert_eq!(chosen(text, Some(&choice)), None);
        assert_eq!(chosen("no link here", None), None);
        assert_eq!(
            chosen("https://en.wikipedia.org/wiki/A_(b)", None),
            Some("https://en.wikipedia.org/wiki/A_(b)")
        );
    }

    #[test]
    fn only_the_open_internet_is_asked() {
        for (url, asked) in [
            ("https://example.org/a", true),
            ("http://localhost:3000/", false),
            ("http://192.168.1.1/admin", false),
            ("http://[::1]/", false),
            ("http://router/", false),
            ("http://printer.local/", false),
            ("file:///etc/passwd", false),
        ] {
            assert_eq!(open(&Url::parse(url).unwrap()), asked, "{url}");
        }
    }

    #[test]
    fn a_page_says_what_is_on_its_card() {
        let (card, picture) = read(
            r#"<html><head><title>Other</title>
            <meta charset="utf-8"><meta content="Rock &amp; Roll &#8212; news" property="og:title">
            <meta name=description content='Two
              lines'><meta property="og:image" content="/a.png">"#,
        );
        assert_eq!(card.title, "Rock & Roll — news");
        assert_eq!(card.description, "Two lines");
        assert_eq!(picture.as_deref(), Some("/a.png"));
        assert_eq!(read("<title> Only\n this </title>").0.title, "Only this");
        assert_eq!(read("<title>open").0.title, "");
        assert_eq!(unescape("a & b &bogus; &#x41;"), "a & b &bogus; A");
    }

    #[test]
    fn a_picture_is_made_small() {
        let picture = DynamicImage::new_rgba8(1600, 800);
        let mut png = Vec::new();
        picture
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let drawn = drawn(&png).unwrap();
        assert_eq!((drawn.width, drawn.height), (1000, 500));
        let small = imagesize::blob_size(&drawn.small).unwrap();
        assert_eq!((small.width, small.height), (140, 70));
        assert!(super::drawn(b"not a picture").is_none());
    }

    #[test]
    fn a_received_card_is_shown_and_an_advertisement_is_not() {
        let mut words = wa::message::ExtendedTextMessage::default();
        words.text = Some("look https://www.example.org/a/".into());
        words.matched_text = Some("https://www.example.org/a/".into());
        words.title = Some("A page".into());
        words.jpeg_thumbnail = Some(jpeg(&DynamicImage::new_rgb8(20, 10)).unwrap());
        let mut message = wa::Message::default();
        message.extended_text_message = MessageField::some(words);
        let card = of(&message).unwrap();
        let shown = shown(&card, Some(7));
        assert_eq!(shown.site, "example.org");
        assert_eq!(shown.display_url, "www.example.org/a");
        assert_eq!((shown.media[0].file_id, shown.media[0].width), (7, 20));
        assert!(!shown.large);

        let mut advertisement = wa::context_info::ExternalAdReplyInfo::default();
        advertisement.title = Some("Buy".into());
        advertisement.source_url = Some("https://ads.example".into());
        let mut context = wa::ContextInfo::default();
        context.external_ad_reply = MessageField::some(advertisement);
        assert_eq!(of(&wa::Message::text_with_context("hi", context)), None);
        assert_eq!(of(&wa::Message::text("https://example.org")), None);
    }
}
