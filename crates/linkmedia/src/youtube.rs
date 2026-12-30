//! YouTube Shorts and YouTube Music through our own InnerTube client.
//!
//! The player endpoint (`/youtubei/v1/player`) is asked as clients that,
//! in December 2026, get direct stream URLs with neither a PO token nor
//! the player JavaScript (no `n`/signature challenge to run):
//!
//! - `VISIONOS` (101): yt-dlp's default when no JS runtime is available.
//!   Fails for "made for kids" videos. Sometimes answers "Sign in to
//!   confirm you're not a bot" without visitor data; the answer carries
//!   visitor data, and the request is repeated with it.
//! - `IOS_PRODUCER` (92): H.264 and AAC only; works where visionOS fails.
//!
//! Web clients (`WEB`, `MWEB`, `WEB_REMIX`, `TV`…) need PO tokens or the
//! player JS and are not used for streams. `WEB_REMIX` is asked only for a
//! song's metadata (artist, square cover, `musicVideoType`).
//!
//! Streams are DASH: separate video and audio, so a Short's item is a
//! [`Source::Muxed`] pair joined into one MP4 on download (see `mp4mux`).
//! Stream URLs are bound to the requesting IP and expire in about six
//! hours; they are fetched in byte ranges because one long request is
//! throttled and cut off.
//!
//! Some visitors (the visitor data YouTube hands out) get URLs of which
//! only the first megabyte is served, and 403 for everything after it. It
//! goes by the visitor, not by the URL: every URL that visitor is given is
//! the same. A refused download is asked for again as a new visitor
//! ([`YouTube::forget_visitor`]).

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::de;
use crate::error::{extract, Error, Result};
use crate::http::Http;
use crate::model::{
    extension, image_mime, Author, HttpSource, Item, ItemKind, Kind, LinkMedia, Site, Source,
};
use crate::Extractor;

/// Range size for stream downloads (yt-dlp's `http_chunk_size` for YouTube).
const CHUNK: u64 = 10 * 1024 * 1024;
/// The tallest short side of a video to download.
const MAX_SHORT_SIDE: u32 = 1080;

/// An InnerTube client identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Profile {
    name: &'static str,
    id: u32,
    version: &'static str,
    user_agent: &'static str,
    device_make: Option<&'static str>,
    device_model: Option<&'static str>,
    os_name: Option<&'static str>,
    os_version: Option<&'static str>,
    host: &'static str,
}

pub(crate) const VISIONOS: Profile = Profile {
    name: "VISIONOS",
    id: 101,
    version: "1.02",
    user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    device_make: Some("Apple"),
    device_model: Some("RealityDevice17,1"),
    os_name: Some("visionOS"),
    os_version: Some("26.5.23O471"),
    host: "www.youtube.com",
};

pub(crate) const IOS_PRODUCER: Profile = Profile {
    name: "IOS_PRODUCER",
    id: 92,
    version: "0.147.945",
    user_agent:
        "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
    device_make: Some("Apple"),
    device_model: Some("iPhone16,2"),
    os_name: Some("iPhone"),
    os_version: Some("18.3.2.22D82"),
    host: "www.youtube.com",
};

/// YouTube Music's web client, for song metadata only.
pub(crate) const WEB_REMIX: Profile = Profile {
    name: "WEB_REMIX",
    id: 67,
    version: "1.20261208.01.00",
    user_agent: crate::http::BROWSER_UA,
    device_make: None,
    device_model: None,
    os_name: None,
    os_version: None,
    host: "music.youtube.com",
};

/// The stream clients, in the order they are tried.
const STREAM_CLIENTS: [Profile; 2] = [VISIONOS, IOS_PRODUCER];

/// A YouTube link, parsed without contacting YouTube.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct YouTubeLink {
    pub id: String,
    /// A music.youtube.com link.
    pub music: bool,
    /// A `/shorts/` link.
    pub shorts: bool,
}

impl YouTubeLink {
    pub(crate) fn site(&self) -> Site {
        if self.music {
            Site::YouTubeMusic
        } else {
            Site::YouTube
        }
    }
}

fn is_video_id(s: &str) -> bool {
    s.len() == 11
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn parse_link(url: &Url) -> Option<YouTubeLink> {
    let host = url.host_str()?.to_ascii_lowercase();
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let query_id = || {
        url.query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())
            .filter(|v| is_video_id(v))
    };
    let (id, music, shorts) = match host.as_str() {
        "youtu.be" => (
            segments
                .first()
                .map(|s| s.to_string())
                .filter(|s| is_video_id(s))?,
            false,
            false,
        ),
        "music.youtube.com" => match segments.as_slice() {
            ["watch"] => (query_id()?, true, false),
            _ => return None,
        },
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "www.youtube-nocookie.com" => {
            match segments.as_slice() {
                ["watch"] => (query_id()?, false, false),
                ["shorts", id] if is_video_id(id) => (id.to_string(), false, true),
                ["embed" | "v" | "live", id] if is_video_id(id) => (id.to_string(), false, false),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(YouTubeLink { id, music, shorts })
}

// ---- InnerTube request ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerRequest<'a> {
    context: RequestContext<'a>,
    video_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    playback_context: Option<PlaybackContext>,
    content_check_ok: bool,
    racy_check_ok: bool,
}

#[derive(Serialize)]
struct RequestContext<'a> {
    client: ClientInfo<'a>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientInfo<'a> {
    client_name: &'static str,
    client_version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    device_make: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    device_model: Option<&'static str>,
    user_agent: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    os_name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    os_version: Option<&'static str>,
    hl: &'static str,
    gl: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    visitor_data: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaybackContext {
    content_playback_context: ContentPlaybackContext,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ContentPlaybackContext {
    html5_preference: &'static str,
}

// ---- InnerTube response (only the fields this crate reads) ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlayerResponse {
    response_context: Option<ResponseContext>,
    playability_status: Option<PlayabilityStatus>,
    streaming_data: Option<StreamingData>,
    video_details: Option<VideoDetails>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResponseContext {
    visitor_data: Option<String>,
}

#[derive(Deserialize)]
struct PlayabilityStatus {
    #[serde(default, deserialize_with = "de::null_string")]
    status: String,
    reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StreamingData {
    #[serde(default)]
    formats: Vec<Format>,
    #[serde(default)]
    adaptive_formats: Vec<Format>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Format {
    url: Option<String>,
    #[serde(default, deserialize_with = "de::null_string")]
    mime_type: String,
    #[serde(default, deserialize_with = "de::opt_u64")]
    bitrate: Option<u64>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    width: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    height: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u64")]
    content_length: Option<u64>,
    #[serde(default, deserialize_with = "de::opt_u64")]
    approx_duration_ms: Option<u64>,
    /// A loudness-normalised copy of the audio; the original is preferred.
    #[serde(default)]
    is_drc: bool,
    audio_track: Option<AudioTrack>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioTrack {
    #[serde(default)]
    audio_is_default: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VideoDetails {
    #[serde(default, deserialize_with = "de::null_string")]
    title: String,
    #[serde(default, deserialize_with = "de::null_string")]
    author: String,
    #[serde(default, deserialize_with = "de::opt_f64")]
    length_seconds: Option<f64>,
    thumbnail: Option<Thumbnails>,
    music_video_type: Option<String>,
}

#[derive(Deserialize)]
struct Thumbnails {
    #[serde(default)]
    thumbnails: Vec<Thumbnail>,
}

#[derive(Deserialize)]
struct Thumbnail {
    url: String,
    #[serde(default, deserialize_with = "de::opt_u32")]
    width: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    height: Option<u32>,
}

// ---- Choosing streams ----

impl Format {
    fn mime(&self) -> &str {
        self.mime_type.split(';').next().unwrap_or("").trim()
    }

    fn codecs(&self) -> &str {
        self.mime_type
            .split("codecs=")
            .nth(1)
            .unwrap_or("")
            .trim_matches(|c| c == '"' || c == ' ')
    }

    fn usable(&self) -> bool {
        self.url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://"))
    }

    fn default_audio(&self) -> bool {
        !self.is_drc && self.audio_track.as_ref().is_none_or(|t| t.audio_is_default)
    }

    fn source(&self, profile: &Profile) -> HttpSource {
        let mut source = HttpSource::new(self.url.clone().unwrap_or_default())
            .header("User-Agent", profile.user_agent);
        source.size = self.content_length;
        source.chunk_size = Some(CHUNK);
        source
    }
}

/// The best video stream an MP4 muxer can take: H.264 first (plays in
/// every shell), then AV1 in MP4; no taller than 1080 on the short side.
fn pick_video(formats: &[Format]) -> Option<&Format> {
    formats
        .iter()
        .filter(|f| f.usable() && f.mime() == "video/mp4")
        .filter(|f| f.codecs().starts_with("avc1") || f.codecs().starts_with("av01"))
        .filter(|f| f.width.unwrap_or(0).min(f.height.unwrap_or(0)) <= MAX_SHORT_SIDE)
        .max_by_key(|f| {
            (
                f.codecs().starts_with("avc1"),
                u64::from(f.width.unwrap_or(0)) * u64::from(f.height.unwrap_or(0)),
                f.bitrate.unwrap_or(0),
            )
        })
}

/// The best audio stream: AAC in MP4 first (plays everywhere and forwards
/// to Telegram as music on every client), Opus in WebM otherwise.
fn pick_audio(formats: &[Format], mp4_only: bool) -> Option<&Format> {
    formats
        .iter()
        .filter(|f| f.usable() && f.mime().starts_with("audio/") && f.default_audio())
        .filter(|f| !mp4_only || f.mime() == "audio/mp4")
        .max_by_key(|f| (f.mime() == "audio/mp4", f.bitrate.unwrap_or(0)))
}

fn largest_thumbnail(details: &VideoDetails) -> Option<&Thumbnail> {
    details
        .thumbnail
        .as_ref()?
        .thumbnails
        .iter()
        .filter(|t| t.url.starts_with("https://"))
        .max_by_key(|t| u64::from(t.width.unwrap_or(0)) * u64::from(t.height.unwrap_or(0)))
}

/// Album art URLs (googleusercontent.com) take their size after `=`; ask
/// for 1200 px instead of the 544 px the player lists.
fn album_art(thumbnail: &Thumbnail) -> (String, Option<u32>, Option<u32>) {
    let url = &thumbnail.url;
    if url.contains("googleusercontent.com/") {
        if let Some((base, _)) = url.rsplit_once('=') {
            return (format!("{base}=w1200-h1200-l90-rj"), Some(1200), Some(1200));
        }
    }
    (url.clone(), thumbnail.width, thumbnail.height)
}

fn expiry(url: &str) -> Option<u64> {
    Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(k, _)| k == "expire")
        .and_then(|(_, v)| v.parse().ok())
}

/// Builds the link's media from a stream client's player response and,
/// for songs, `WEB_REMIX`'s details.
pub(crate) fn media_from_player(
    link: &YouTubeLink,
    player: PlayerResponse,
    profile: &Profile,
    music: Option<VideoDetails>,
) -> Result<LinkMedia> {
    let site = link.site();
    let streaming = player
        .streaming_data
        .ok_or_else(|| extract(site, "no streamingData"))?;
    let formats: Vec<Format> = streaming
        .adaptive_formats
        .into_iter()
        .chain(streaming.formats)
        .collect();
    let details = player
        .video_details
        .ok_or_else(|| extract(site, "no videoDetails"))?;
    let is_song = music
        .as_ref()
        .and_then(|m| m.music_video_type.as_deref())
        .is_some_and(|t| t == "MUSIC_VIDEO_TYPE_ATV");
    let audio_only = !link.shorts && (link.music || is_song);
    let stem = format!("{}-{}", site.slug(), link.id);

    let (item, kind) = if audio_only {
        let audio = pick_audio(&formats, false)
            .ok_or_else(|| extract(site, "no audio stream with a URL"))?;
        let mime = audio.mime().to_owned();
        let item = Item {
            kind: ItemKind::Audio,
            file_name: format!("{stem}.{}", extension(&mime)),
            mime,
            source: audio.source(profile).into(),
            size: audio.content_length,
            width: None,
            height: None,
            duration: audio.approx_duration_ms.map(|ms| ms as f64 / 1000.0),
        };
        (item, Kind::Audio)
    } else {
        let video = pick_video(&formats)
            .ok_or_else(|| extract(site, "no H.264 or AV1 MP4 video stream with a URL"))?;
        let audio = pick_audio(&formats, true)
            .ok_or_else(|| extract(site, "no AAC audio stream with a URL"))?;
        let item = Item {
            kind: ItemKind::Video,
            file_name: format!("{stem}.mp4"),
            mime: "video/mp4".to_owned(),
            source: Source::Muxed {
                video: video.source(profile),
                audio: audio.source(profile),
            },
            size: video
                .content_length
                .zip(audio.content_length)
                .map(|(v, a)| v + a),
            width: video.width,
            height: video.height,
            duration: video.approx_duration_ms.map(|ms| ms as f64 / 1000.0),
        };
        (item, Kind::Video)
    };
    let expires_at = match &item.source {
        Source::Http(source) => expiry(&source.url),
        Source::Muxed { video, .. } => expiry(&video.url),
    };

    // A song's metadata from YouTube Music when it answered; the stream
    // client's otherwise (its author is the "Artist - Topic" channel).
    let (title, author_name, thumbnail) = match music.filter(|_| audio_only) {
        Some(music) => {
            let thumbnail = largest_thumbnail(&music).map(album_art);
            let title = if music.title.is_empty() {
                details.title.clone()
            } else {
                music.title
            };
            let author = if music.author.is_empty() {
                details.author.clone()
            } else {
                music.author
            };
            (title, author, thumbnail)
        }
        None => (
            details.title.clone(),
            details.author.clone(),
            largest_thumbnail(&details).map(|t| (t.url.clone(), t.width, t.height)),
        ),
    };
    let author_name = author_name.trim_end_matches(" - Topic").trim().to_owned();
    let thumbnail = thumbnail.map(|(url, width, height)| {
        let mime = image_mime(&url);
        Item {
            kind: ItemKind::Photo,
            file_name: format!("{stem}-cover.{}", extension(mime)),
            mime: mime.to_owned(),
            source: HttpSource::new(url).into(),
            size: None,
            width,
            height,
            duration: None,
        }
    });
    let url = match (link.music, link.shorts) {
        (true, _) => format!("https://music.youtube.com/watch?v={}", link.id),
        (false, true) => format!("https://www.youtube.com/shorts/{}", link.id),
        (false, false) => format!("https://www.youtube.com/watch?v={}", link.id),
    };
    Ok(LinkMedia {
        site,
        id: link.id.clone(),
        url,
        kind,
        title: (!title.trim().is_empty()).then(|| title.trim().to_owned()),
        author: (!author_name.is_empty()).then_some(Author {
            name: author_name,
            handle: None,
        }),
        duration: item.duration.or(details.length_seconds),
        items: vec![item],
        thumbnail,
        expires_at,
    })
}

// ---- The extractor ----

#[derive(Default)]
pub(crate) struct YouTube {
    /// Visitor data YouTube gave this client; sent with later requests.
    visitor: Mutex<Option<String>>,
}

impl YouTube {
    fn visitor(&self) -> Option<String> {
        self.visitor.lock().ok()?.clone()
    }

    /// The next request is a new visitor's.
    pub(crate) fn forget_visitor(&self) {
        if let Ok(mut slot) = self.visitor.lock() {
            *slot = None;
        }
    }

    fn remember_visitor(&self, player: &PlayerResponse) {
        let Some(visitor) = player
            .response_context
            .as_ref()
            .and_then(|c| c.visitor_data.clone())
        else {
            return;
        };
        if let Ok(mut slot) = self.visitor.lock() {
            slot.get_or_insert(visitor);
        }
    }

    async fn call_player(
        &self,
        http: &Http,
        profile: &Profile,
        id: &str,
        visitor: Option<&str>,
    ) -> Result<PlayerResponse> {
        let streams = profile.name != WEB_REMIX.name;
        let request = PlayerRequest {
            context: RequestContext {
                client: ClientInfo {
                    client_name: profile.name,
                    client_version: profile.version,
                    device_make: profile.device_make,
                    device_model: profile.device_model,
                    user_agent: profile.user_agent,
                    os_name: profile.os_name,
                    os_version: profile.os_version,
                    hl: "en",
                    gl: "US",
                    visitor_data: visitor,
                },
            },
            video_id: id,
            playback_context: streams.then_some(PlaybackContext {
                content_playback_context: ContentPlaybackContext {
                    html5_preference: "HTML5_PREF_WANTS",
                },
            }),
            content_check_ok: true,
            racy_check_ok: true,
        };
        let client_id = profile.id.to_string();
        let origin = format!("https://{}", profile.host);
        let mut headers = vec![
            ("User-Agent", profile.user_agent),
            ("X-YouTube-Client-Name", client_id.as_str()),
            ("X-YouTube-Client-Version", profile.version),
            ("Origin", origin.as_str()),
            ("Accept-Language", "en-US,en;q=0.9"),
        ];
        if let Some(visitor) = visitor {
            headers.push(("X-Goog-Visitor-Id", visitor));
        }
        let url = format!(
            "https://{}/youtubei/v1/player?prettyPrint=false",
            profile.host
        );
        http.post_json(&url, &headers, &request).await
    }

    /// A stream client's player response with usable streams.
    async fn player(&self, http: &Http, link: &YouTubeLink) -> Result<(PlayerResponse, Profile)> {
        let site = link.site();
        let mut reasons = Vec::new();
        let mut bot_check = false;
        for profile in STREAM_CLIENTS {
            let mut visitor = self.visitor();
            for _attempt in 0..2 {
                let sent_visitor = visitor.is_some();
                let player = match self
                    .call_player(http, &profile, &link.id, visitor.as_deref())
                    .await
                {
                    Ok(player) => player,
                    Err(error) => {
                        reasons.push(format!("{}: {error}", profile.name));
                        break;
                    }
                };
                self.remember_visitor(&player);
                let status = player.playability_status.as_ref();
                let state = status.map(|s| s.status.as_str()).unwrap_or("");
                let reason = status.and_then(|s| s.reason.clone()).unwrap_or_default();
                let has_streams = player.streaming_data.as_ref().is_some_and(|s| {
                    s.adaptive_formats
                        .iter()
                        .chain(&s.formats)
                        .any(Format::usable)
                });
                if state == "OK" && has_streams {
                    return Ok((player, profile));
                }
                if state == "ERROR" {
                    return Err(Error::Unavailable {
                        site,
                        reason: if reason.is_empty() {
                            "video unavailable".to_owned()
                        } else {
                            reason
                        },
                    });
                }
                bot_check |= reason.contains("not a bot");
                reasons.push(
                    format!("{}: {state} {reason}", profile.name)
                        .trim()
                        .to_owned(),
                );
                // Repeat once with the visitor data the refusal carried.
                match self.visitor() {
                    Some(new) if !sent_visitor && state == "LOGIN_REQUIRED" => visitor = Some(new),
                    _ => break,
                }
            }
        }
        let reason = reasons.join("; ");
        Err(if bot_check || reason.contains("LOGIN_REQUIRED") {
            Error::LoginRequired { site, reason }
        } else {
            Error::Unavailable { site, reason }
        })
    }

    /// The song's details from YouTube Music's web client (no streams).
    async fn music_details(&self, http: &Http, id: &str) -> Result<VideoDetails> {
        let visitor = self.visitor();
        let player = self
            .call_player(http, &WEB_REMIX, id, visitor.as_deref())
            .await?;
        self.remember_visitor(&player);
        player
            .video_details
            .ok_or_else(|| extract(Site::YouTubeMusic, "no videoDetails from YouTube Music"))
    }
}

impl Extractor for YouTube {
    fn recognizes(&self, url: &Url) -> bool {
        parse_link(url).is_some()
    }

    async fn resolve(&self, http: &Http, url: &Url) -> Result<LinkMedia> {
        let link = parse_link(url).ok_or_else(|| Error::Unsupported(url.to_string()))?;
        let (player, profile) = self.player(http, &link).await?;
        // Shorts are videos; other links may be songs, which YouTube Music
        // knows. Its metadata is optional: a failure keeps the stream
        // client's title and author.
        let music = if link.shorts {
            None
        } else {
            self.music_details(http, &link.id).await.ok()
        };
        media_from_player(&link, player, &profile, music)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn link(url: &str) -> Option<YouTubeLink> {
        parse_link(&Url::parse(url).unwrap())
    }

    #[test]
    fn a_forgotten_visitor_gives_way_to_the_next() {
        let answer = |visitor: &str| -> PlayerResponse {
            serde_json::from_str(&format!(
                r#"{{"responseContext":{{"visitorData":"{visitor}"}}}}"#
            ))
            .unwrap()
        };
        let youtube = YouTube::default();
        youtube.remember_visitor(&answer("a"));
        youtube.remember_visitor(&answer("b"));
        assert_eq!(youtube.visitor().as_deref(), Some("a"));
        youtube.forget_visitor();
        assert_eq!(youtube.visitor(), None);
        youtube.remember_visitor(&answer("b"));
        assert_eq!(youtube.visitor().as_deref(), Some("b"));
    }

    #[test]
    fn parses_links() {
        let l = |id: &str, music, shorts| {
            Some(YouTubeLink {
                id: id.into(),
                music,
                shorts,
            })
        };
        assert_eq!(
            link("https://youtube.com/shorts/BGQWPY4IigY?si=abc"),
            l("BGQWPY4IigY", false, true)
        );
        assert_eq!(
            link("https://m.youtube.com/shorts/BGQWPY4IigY"),
            l("BGQWPY4IigY", false, true)
        );
        assert_eq!(
            link("https://music.youtube.com/watch?v=lYBUbBu4W08&si=x"),
            l("lYBUbBu4W08", true, false)
        );
        assert_eq!(
            link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1"),
            l("dQw4w9WgXcQ", false, false)
        );
        assert_eq!(
            link("https://youtu.be/dQw4w9WgXcQ?t=3"),
            l("dQw4w9WgXcQ", false, false)
        );
        assert_eq!(
            link("https://www.youtube.com/embed/dQw4w9WgXcQ"),
            l("dQw4w9WgXcQ", false, false)
        );
        assert_eq!(
            link("https://music.youtube.com/playlist?list=OLAK5uy_x"),
            None
        );
        assert_eq!(link("https://www.youtube.com/watch?v=short"), None);
        assert_eq!(link("https://www.youtube.com/@channel/shorts"), None);
    }

    #[test]
    fn short_from_fixture_is_muxed_h264_and_aac() {
        let player: PlayerResponse =
            serde_json::from_str(&fixture("youtube-short-player.json")).unwrap();
        let media = media_from_player(
            &link("https://youtube.com/shorts/BGQWPY4IigY").unwrap(),
            player,
            &VISIONOS,
            None,
        )
        .unwrap();
        assert_eq!(media.site, Site::YouTube);
        assert_eq!(media.kind, Kind::Video);
        assert_eq!(media.url, "https://www.youtube.com/shorts/BGQWPY4IigY");
        assert_eq!(media.title.as_deref(), Some("Example short title"));
        assert_eq!(
            media.author.as_ref().map(|a| a.name.as_str()),
            Some("Example Channel")
        );
        let item = &media.items[0];
        assert_eq!(item.file_name, "youtube-BGQWPY4IigY.mp4");
        assert_eq!((item.width, item.height), (Some(608), Some(1080)));
        let Source::Muxed { video, audio } = &item.source else {
            panic!("a Short is muxed")
        };
        assert!(video.url.contains("itag=137"), "{}", video.url);
        assert!(audio.url.contains("itag=140"), "{}", audio.url);
        assert!(
            !audio.url.contains("drc"),
            "the original audio, not the DRC copy"
        );
        assert_eq!(video.chunk_size, Some(CHUNK));
        assert_eq!(
            video.headers,
            [("User-Agent".to_owned(), VISIONOS.user_agent.to_owned())]
        );
        assert_eq!(item.size, Some(1_781_095 + 233_717));
        assert_eq!(media.expires_at, Some(1_797_370_000));
    }

    #[test]
    fn song_from_fixture_is_aac_with_music_metadata() {
        let player: PlayerResponse =
            serde_json::from_str(&fixture("youtube-song-player.json")).unwrap();
        let music: PlayerResponse =
            serde_json::from_str(&fixture("youtube-music-details.json")).unwrap();
        let link = link("https://music.youtube.com/watch?v=lYBUbBu4W08").unwrap();
        let media = media_from_player(&link, player, &VISIONOS, music.video_details).unwrap();
        assert_eq!(media.site, Site::YouTubeMusic);
        assert_eq!(media.kind, Kind::Audio);
        assert_eq!(media.title.as_deref(), Some("Example Song"));
        assert_eq!(
            media.author.as_ref().map(|a| a.name.as_str()),
            Some("Example Artist")
        );
        let item = &media.items[0];
        assert_eq!(item.file_name, "youtube-music-lYBUbBu4W08.m4a");
        assert_eq!(item.mime, "audio/mp4");
        assert_eq!(item.size, Some(3_459_077));
        let cover = media.thumbnail.unwrap();
        assert!(
            cover.source
                == Source::Http(HttpSource::new(
                    "https://lh3.googleusercontent.com/example-art=w1200-h1200-l90-rj"
                ))
        );
        assert_eq!(cover.width, Some(1200));
    }

    #[test]
    fn plain_watch_link_of_a_song_is_audio() {
        let player: PlayerResponse =
            serde_json::from_str(&fixture("youtube-song-player.json")).unwrap();
        let music: PlayerResponse =
            serde_json::from_str(&fixture("youtube-music-details.json")).unwrap();
        let link = link("https://www.youtube.com/watch?v=lYBUbBu4W08").unwrap();
        let media = media_from_player(&link, player, &VISIONOS, music.video_details).unwrap();
        assert_eq!(media.site, Site::YouTube);
        assert_eq!(media.kind, Kind::Audio);
        assert_eq!(media.items[0].file_name, "youtube-lYBUbBu4W08.m4a");
    }

    #[test]
    fn song_without_music_metadata_strips_topic() {
        let player: PlayerResponse =
            serde_json::from_str(&fixture("youtube-song-player.json")).unwrap();
        let link = link("https://music.youtube.com/watch?v=lYBUbBu4W08").unwrap();
        let media = media_from_player(&link, player, &VISIONOS, None).unwrap();
        assert_eq!(
            media.author.as_ref().map(|a| a.name.as_str()),
            Some("Example Artist")
        );
    }

    #[test]
    fn request_shape_matches_innertube() {
        let request = PlayerRequest {
            context: RequestContext {
                client: ClientInfo {
                    client_name: VISIONOS.name,
                    client_version: VISIONOS.version,
                    device_make: VISIONOS.device_make,
                    device_model: VISIONOS.device_model,
                    user_agent: VISIONOS.user_agent,
                    os_name: VISIONOS.os_name,
                    os_version: VISIONOS.os_version,
                    hl: "en",
                    gl: "US",
                    visitor_data: Some("Cgt"),
                },
            },
            video_id: "BGQWPY4IigY",
            playback_context: Some(PlaybackContext {
                content_playback_context: ContentPlaybackContext {
                    html5_preference: "HTML5_PREF_WANTS",
                },
            }),
            content_check_ok: true,
            racy_check_ok: true,
        };
        let json = serde_json::to_string(&request).unwrap();
        assert!(
            json.contains(r#""clientName":"VISIONOS","clientVersion":"1.02""#),
            "{json}"
        );
        assert!(json.contains(r#""visitorData":"Cgt""#));
        assert!(json.contains(
            r#""playbackContext":{"contentPlaybackContext":{"html5Preference":"HTML5_PREF_WANTS"}}"#
        ));
        assert!(json.contains(r#""contentCheckOk":true,"racyCheckOk":true"#));
    }
}
