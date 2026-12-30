//! What a resolved link holds: the site, what kind of media it is, and the
//! files (items) to download. Everything is serde so a shell can keep a
//! resolved link and download its items later (until the URLs expire).

use serde::{Deserialize, Serialize};

/// The site a link points to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Site {
    TikTok,
    Instagram,
    YouTube,
    YouTubeMusic,
}

impl Site {
    /// Lower-case name used in file names.
    pub fn slug(self) -> &'static str {
        match self {
            Site::TikTok => "tiktok",
            Site::Instagram => "instagram",
            Site::YouTube => "youtube",
            Site::YouTubeMusic => "youtube-music",
        }
    }
}

impl std::fmt::Display for Site {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Site::TikTok => "TikTok",
            Site::Instagram => "Instagram",
            Site::YouTube => "YouTube",
            Site::YouTubeMusic => "YouTube Music",
        })
    }
}

/// What the link is, as the page shows it: a video (in the bubble), music
/// (in the Player), or photos (an album; an Instagram collection may mix
/// photos and videos).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Video,
    Audio,
    Photos,
}

/// The kind of one downloadable file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Video,
    Audio,
    Photo,
}

/// A link's media: the post, video or song behind one URL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkMedia {
    pub site: Site,
    /// The site's id of the post or video (TikTok aweme id, Instagram
    /// shortcode, YouTube video id).
    pub id: String,
    /// The canonical URL of the post.
    pub url: String,
    pub kind: Kind,
    /// Caption, video title or song title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<Author>,
    /// Seconds, for a video or a song.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// The files, in the site's order: one video, one song, or every photo
    /// (and video) of a collection, then a TikTok slideshow's music.
    pub items: Vec<Item>,
    /// The cover picture (video poster, album art).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<Item>,
    /// Unix seconds after which the item URLs stop working, when the site
    /// says so. Resolve again after this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
}

/// Who posted it: the display name and, where the site has one, the
/// handle (TikTok `uniqueId`, Instagram username).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Author {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
}

/// One downloadable file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub kind: ItemKind,
    /// File name to save it under (no directory).
    pub file_name: String,
    pub mime: String,
    pub source: Source,
    /// Bytes, when the site says so before downloading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
}

/// Where an item's bytes come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Source {
    /// One file over HTTPS.
    Http(HttpSource),
    /// A video-only and an audio-only fragmented MP4 stream, joined into one
    /// MP4 file on download (YouTube serves only these at good quality).
    Muxed {
        video: HttpSource,
        audio: HttpSource,
    },
}

/// An HTTPS file and the request headers its server wants (Referer, the
/// page's cookies, the User-Agent the URL was issued to).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpSource {
    pub url: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<(String, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Fetch in byte ranges of this size (YouTube throttles and cuts off
    /// one long request).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chunk_size: Option<u64>,
}

impl HttpSource {
    pub(crate) fn new(url: impl Into<String>) -> Self {
        HttpSource {
            url: url.into(),
            headers: Vec::new(),
            size: None,
            chunk_size: None,
        }
    }

    pub(crate) fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }
}

impl From<HttpSource> for Source {
    fn from(source: HttpSource) -> Self {
        Source::Http(source)
    }
}

/// File extension for a MIME type of the media this crate downloads.
pub(crate) fn extension(mime: &str) -> &'static str {
    match mime.split(';').next().unwrap_or("").trim() {
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/mp4" => "m4a",
        "audio/webm" => "webm",
        "audio/mpeg" => "mp3",
        "audio/aac" => "aac",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/heic" => "heic",
        "image/avif" => "avif",
        _ => "bin",
    }
}

/// Guesses an image's MIME type from its URL (CDN URLs carry the format in
/// the path or the `stp`/`format` query); JPEG when nothing says otherwise.
pub(crate) fn image_mime(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    let path = lower.split('?').next().unwrap_or("");
    if path.ends_with(".webp") || lower.contains("dst-webp") || lower.contains("format=webp") {
        "image/webp"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".heic") {
        "image/heic"
    } else if path.ends_with(".avif") {
        "image/avif"
    } else {
        "image/jpeg"
    }
}
