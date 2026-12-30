//! TikTok: video posts and photo posts (slideshows), from the web page's
//! `__UNIVERSAL_DATA_FOR_REHYDRATION__` state, as TikTok's own web app
//! reads it.
//!
//! - A video's `bitrateInfo` renditions are the web player's, without the
//!   watermark (`downloadAddr` is the watermarked file and is the last
//!   resort). H.264 is preferred over H.265 so every shell can play it.
//! - The video CDN wants the page's `tt_chain_token` cookie and a TikTok
//!   Referer (either alone gets 403), so the video item carries them.
//!   Images, covers and music load without cookies.
//! - A photo post's `/photo/ID` page has no post data; `/video/ID` has it,
//!   with `imagePost` (as Cobalt and gallery-dl do).
//! - TikTok may answer with a proof-of-work page instead of the post: a
//!   SHA-256 puzzle whose answer becomes a cookie (as yt-dlp solves it).

use base64::engine::general_purpose::{STANDARD, STANDARD_PAD_INDIFFERENT};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::de;
use crate::error::{extract, Error, Result};
use crate::http::{Http, BROWSER_UA, NAVIGATE};
use crate::model::{
    extension, image_mime, Author, HttpSource, Item, ItemKind, Kind, LinkMedia, Site, Source,
};
use crate::scan;
use crate::Extractor;

const SITE: Site = Site::TikTok;
const REFERER: &str = "https://www.tiktok.com/";

/// A TikTok link, parsed without contacting TikTok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TikTokLink {
    /// A video or photo post.
    Post { user: Option<String>, id: String },
    /// A share link (`vm.tiktok.com/…`, `vt.tiktok.com/…`, `tiktok.com/t/…`)
    /// that redirects to a post.
    Short(String),
}

fn is_id(s: &str) -> bool {
    s.len() >= 10 && s.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn parse_link(url: &Url) -> Option<TikTokLink> {
    let host = url.host_str()?.to_ascii_lowercase();
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    match host.as_str() {
        "vm.tiktok.com" | "vt.tiktok.com" => {
            (!segments.is_empty()).then(|| TikTokLink::Short(url.to_string()))
        }
        "tiktok.com" | "www.tiktok.com" | "m.tiktok.com" => match segments.as_slice() {
            [user, "video" | "photo", id, ..] if user.starts_with('@') && is_id(id) => {
                let user = user.trim_start_matches('@');
                Some(TikTokLink::Post {
                    user: (!user.is_empty()).then(|| user.to_owned()),
                    id: (*id).to_owned(),
                })
            }
            ["t", code, ..] if !code.is_empty() => Some(TikTokLink::Short(url.to_string())),
            ["v", file] => {
                let id = file.trim_end_matches(".html");
                is_id(id).then(|| TikTokLink::Post {
                    user: None,
                    id: id.to_owned(),
                })
            }
            ["embed", "v2", id] | ["embed", id] | ["player", "v1", id] if is_id(id) => {
                Some(TikTokLink::Post {
                    user: None,
                    id: (*id).to_owned(),
                })
            }
            _ => None,
        },
        _ => None,
    }
}

// ---- The page's state (typed; only the fields this crate reads) ----

#[derive(Deserialize)]
struct UniversalData {
    #[serde(rename = "__DEFAULT_SCOPE__")]
    scope: Scope,
}

#[derive(Deserialize)]
struct Scope {
    #[serde(rename = "webapp.video-detail")]
    video_detail: Option<VideoDetail>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoDetail {
    #[serde(default)]
    status_code: i64,
    #[serde(default, deserialize_with = "de::null_string")]
    status_msg: String,
    item_info: Option<ItemInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemInfo {
    item_struct: Option<ItemStruct>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemStruct {
    #[serde(default, deserialize_with = "de::id_string")]
    id: String,
    #[serde(default, deserialize_with = "de::null_string")]
    desc: String,
    video: Option<Video>,
    author: Option<PostAuthor>,
    music: Option<Music>,
    image_post: Option<ImagePost>,
    #[serde(default)]
    is_content_classified: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Video {
    #[serde(default, deserialize_with = "de::opt_u32")]
    width: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    height: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_f64")]
    duration: Option<f64>,
    #[serde(default, deserialize_with = "de::null_string")]
    cover: String,
    #[serde(default, deserialize_with = "de::null_string")]
    origin_cover: String,
    #[serde(default, deserialize_with = "de::null_string")]
    play_addr: String,
    #[serde(default, deserialize_with = "de::null_string")]
    download_addr: String,
    #[serde(default)]
    bitrate_info: Vec<BitrateInfo>,
}

#[derive(Deserialize)]
struct BitrateInfo {
    #[serde(rename = "Bitrate", default, deserialize_with = "de::opt_u64")]
    bitrate: Option<u64>,
    #[serde(rename = "CodecType", default, deserialize_with = "de::null_string")]
    codec_type: String,
    #[serde(rename = "PlayAddr")]
    play_addr: Option<PlayAddr>,
}

#[derive(Deserialize)]
struct PlayAddr {
    #[serde(rename = "DataSize", default, deserialize_with = "de::opt_u64")]
    data_size: Option<u64>,
    #[serde(rename = "Width", default, deserialize_with = "de::opt_u32")]
    width: Option<u32>,
    #[serde(rename = "Height", default, deserialize_with = "de::opt_u32")]
    height: Option<u32>,
    #[serde(rename = "UrlList", default)]
    url_list: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PostAuthor {
    #[serde(default, deserialize_with = "de::null_string")]
    unique_id: String,
    #[serde(default, deserialize_with = "de::null_string")]
    nickname: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Music {
    play_url: Option<String>,
    #[serde(default, deserialize_with = "de::opt_f64")]
    duration: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImagePost {
    #[serde(default)]
    images: Vec<PostImage>,
    cover: Option<PostImage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PostImage {
    #[serde(rename = "imageURL")]
    image_url: Option<UrlList>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    image_width: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    image_height: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UrlList {
    #[serde(default)]
    url_list: Vec<String>,
}

// ---- The proof-of-work page ----

/// The challenge in the `cs` element. Unknown fields are kept: the answer
/// cookie echoes the whole challenge back with `d` added.
#[derive(Deserialize, Serialize)]
struct Challenge {
    v: ChallengeValues,
    #[serde(skip_serializing_if = "Option::is_none")]
    d: Option<String>,
    #[serde(flatten)]
    rest: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize, Serialize)]
struct ChallengeValues {
    /// Base64 prefix to hash.
    a: String,
    /// Base64 SHA-256 digest to reach.
    c: String,
    #[serde(flatten)]
    rest: serde_json::Map<String, serde_json::Value>,
}

/// Solves the proof-of-work page: finds `n` with
/// `sha256(a ‖ decimal(n)) == c` and returns the cookies to send.
fn solve_challenge(html: &str) -> Result<Vec<(String, String)>> {
    let encoded = scan::attr_of_id(html, "cs", "class")
        .ok_or_else(|| extract(SITE, "neither post data nor a challenge in the page"))?;
    let bad = |what: &str| extract(SITE, format!("challenge: bad {what}"));
    let mut challenge: Challenge = serde_json::from_slice(
        &STANDARD_PAD_INDIFFERENT
            .decode(encoded)
            .map_err(|_| bad("data"))?,
    )?;
    let prefix = STANDARD_PAD_INDIFFERENT
        .decode(&challenge.v.a)
        .map_err(|_| bad("prefix"))?;
    let expected = STANDARD_PAD_INDIFFERENT
        .decode(&challenge.v.c)
        .map_err(|_| bad("digest"))?;
    let base = Sha256::new_with_prefix(&prefix);
    let answer = (0..=1_000_000u32)
        .map(|n| n.to_string())
        .find(|n| {
            base.clone()
                .chain_update(n.as_bytes())
                .finalize()
                .as_slice()
                == expected.as_slice()
        })
        .ok_or_else(|| extract(SITE, "challenge has no answer below 1000000"))?;
    challenge.d = Some(STANDARD.encode(answer.as_bytes()));
    let name = scan::attr_of_id(html, "wci", "class").ok_or_else(|| bad("cookie name"))?;
    let mut cookies = vec![(
        name.to_owned(),
        STANDARD.encode(serde_json::to_vec(&challenge)?),
    )];
    if let (Some(name), Some(value)) = (
        scan::attr_of_id(html, "rci", "class"),
        scan::attr_of_id(html, "rs", "class"),
    ) {
        cookies.push((name.to_owned(), value.to_owned()));
    }
    Ok(cookies)
}

// ---- From the page to LinkMedia ----

fn universal_data(html: &str) -> Option<Result<UniversalData>> {
    let script = scan::script_by_id(html, "__UNIVERSAL_DATA_FOR_REHYDRATION__")?;
    Some(serde_json::from_str(script).map_err(Error::from))
}

fn first_url(list: &[String]) -> Option<&str> {
    list.iter()
        .map(String::as_str)
        .find(|u| u.starts_with("http"))
}

/// Unix seconds from an `expire`/`x-expires` query parameter.
fn expiry(url: &str) -> Option<u64> {
    Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(k, _)| k == "expire" || k == "x-expires")
        .and_then(|(_, v)| v.parse().ok())
}

fn photo_item(url: &str, width: Option<u32>, height: Option<u32>, file_name: String) -> Item {
    let mime = image_mime(url);
    Item {
        kind: ItemKind::Photo,
        file_name: format!("{file_name}.{}", extension(mime)),
        mime: mime.to_owned(),
        source: HttpSource::new(url).header("Referer", REFERER).into(),
        size: None,
        width,
        height,
        duration: None,
    }
}

/// Builds the link's media from a post page. `cookies` is the page's
/// `Cookie` header value, which the video CDN wants.
fn media_from_page(html: &str, cookies: &str) -> Result<LinkMedia> {
    let data = universal_data(html)
        .ok_or_else(|| extract(SITE, "no __UNIVERSAL_DATA_FOR_REHYDRATION__"))??;
    let detail = data.scope.video_detail.ok_or_else(|| {
        extract(
            SITE,
            "no webapp.video-detail (deleted, private, or a photo URL)",
        )
    })?;
    if detail.status_code != 0 {
        return Err(Error::Unavailable {
            site: SITE,
            reason: format!("status {} {}", detail.status_code, detail.status_msg)
                .trim()
                .to_owned(),
        });
    }
    let post = detail
        .item_info
        .and_then(|info| info.item_struct)
        .ok_or_else(|| extract(SITE, "no itemStruct"))?;
    if post.id.is_empty() {
        return Err(extract(SITE, "itemStruct without an id"));
    }
    let id = post.id;
    let stem = format!("tiktok-{id}");
    let author = post.author.and_then(|a| {
        let handle = (!a.unique_id.is_empty()).then_some(a.unique_id);
        let name = if a.nickname.is_empty() {
            handle.clone()?
        } else {
            a.nickname
        };
        Some(Author { name, handle })
    });
    let url = format!(
        "https://www.tiktok.com/@{}/video/{id}",
        author
            .as_ref()
            .and_then(|a| a.handle.as_deref())
            .unwrap_or("_")
    );
    let title = (!post.desc.trim().is_empty()).then(|| post.desc.trim().to_owned());
    let video = post.video;
    let cover_url = video
        .as_ref()
        .map(|v| {
            if v.origin_cover.is_empty() {
                &v.cover
            } else {
                &v.origin_cover
            }
        })
        .filter(|u| u.starts_with("http"))
        .cloned()
        .or_else(|| {
            let cover = post.image_post.as_ref()?.cover.as_ref()?;
            first_url(&cover.image_url.as_ref()?.url_list).map(str::to_owned)
        });
    let thumbnail = cover_url.map(|u| photo_item(&u, None, None, format!("{stem}-cover")));

    if let Some(image_post) = post.image_post.filter(|p| !p.images.is_empty()) {
        let mut items: Vec<Item> = image_post
            .images
            .iter()
            .enumerate()
            .filter_map(|(i, image)| {
                let url = first_url(&image.image_url.as_ref()?.url_list)?;
                Some(photo_item(
                    url,
                    image.image_width,
                    image.image_height,
                    format!("{stem}-{:02}", i + 1),
                ))
            })
            .collect();
        if items.is_empty() {
            return Err(extract(SITE, "photo post without image URLs"));
        }
        let mut duration = None;
        if let Some(music) = post.music {
            if let Some(play_url) = music.play_url.filter(|u| u.starts_with("http")) {
                duration = music.duration.filter(|d| *d > 0.0);
                items.push(Item {
                    kind: ItemKind::Audio,
                    file_name: format!("{stem}-music.mp3"),
                    mime: "audio/mpeg".to_owned(),
                    source: HttpSource::new(play_url).header("Referer", REFERER).into(),
                    size: None,
                    width: None,
                    height: None,
                    duration,
                });
            }
        }
        let expires_at = items.first().and_then(|i| match &i.source {
            Source::Http(s) => expiry(&s.url),
            Source::Muxed { .. } => None,
        });
        return Ok(LinkMedia {
            site: SITE,
            id,
            url,
            kind: Kind::Photos,
            title,
            author,
            duration,
            items,
            thumbnail,
            expires_at,
        });
    }

    if post.is_content_classified && video.as_ref().is_none_or(|v| v.play_addr.is_empty()) {
        return Err(Error::LoginRequired {
            site: SITE,
            reason: "TikTok marks this post as not for every audience".to_owned(),
        });
    }
    let video = video.ok_or_else(|| extract(SITE, "post has neither video nor images"))?;
    // The best H.264 rendition without the watermark; then any codec; then
    // the web player's address; then the watermarked download.
    let rank = |b: &&BitrateInfo| {
        let addr = b.play_addr.as_ref();
        let pixels = addr.map_or(0, |a| {
            u64::from(a.width.unwrap_or(0)) * u64::from(a.height.unwrap_or(0))
        });
        (
            b.codec_type.starts_with("h264"),
            pixels,
            b.bitrate.unwrap_or(0),
        )
    };
    let best = video
        .bitrate_info
        .iter()
        .filter(|b| {
            b.play_addr
                .as_ref()
                .is_some_and(|a| first_url(&a.url_list).is_some())
        })
        .max_by_key(|b| rank(b));
    let (play_url, size, width, height) = match best.and_then(|b| b.play_addr.as_ref()) {
        Some(addr) => (
            first_url(&addr.url_list).unwrap_or_default().to_owned(),
            addr.data_size,
            addr.width.or(video.width),
            addr.height.or(video.height),
        ),
        None if video.play_addr.starts_with("http") => {
            (video.play_addr.clone(), None, video.width, video.height)
        }
        None if video.download_addr.starts_with("http") => {
            (video.download_addr.clone(), None, video.width, video.height)
        }
        None => return Err(extract(SITE, "video without a playable address")),
    };
    let duration = video.duration.filter(|d| *d > 0.0);
    let mut source = HttpSource::new(&play_url)
        .header("Referer", REFERER)
        .header("User-Agent", BROWSER_UA);
    if !cookies.is_empty() {
        source = source.header("Cookie", cookies);
    }
    source.size = size;
    Ok(LinkMedia {
        site: SITE,
        id,
        url,
        kind: Kind::Video,
        title,
        author,
        duration,
        items: vec![Item {
            kind: ItemKind::Video,
            file_name: format!("{stem}.mp4"),
            mime: "video/mp4".to_owned(),
            source: source.into(),
            size,
            width,
            height,
            duration,
        }],
        thumbnail,
        expires_at: expiry(&play_url),
    })
}

fn page_headers(cookie: Option<&str>) -> Vec<(&str, &str)> {
    let mut headers = vec![("User-Agent", BROWSER_UA)];
    headers.extend_from_slice(NAVIGATE);
    if let Some(cookie) = cookie {
        headers.push(("Cookie", cookie));
    }
    headers
}

/// Follows a share link's redirects to the post it names.
async fn follow_short(http: &Http, url: &str) -> Result<(Option<String>, String)> {
    let mut current = url.to_owned();
    for _ in 0..6 {
        if let Some(TikTokLink::Post { user, id }) =
            Url::parse(&current).ok().as_ref().and_then(parse_link)
        {
            return Ok((user, id));
        }
        match http.redirect_target(&current, &page_headers(None)).await? {
            Some(next) => current = next,
            None => break,
        }
    }
    Err(Error::Unavailable {
        site: SITE,
        reason: format!("the share link does not lead to a post (ended at {current})"),
    })
}

pub(crate) struct TikTok;

impl Extractor for TikTok {
    fn recognizes(&self, url: &Url) -> bool {
        parse_link(url).is_some()
    }

    async fn resolve(&self, http: &Http, url: &Url) -> Result<LinkMedia> {
        let (user, id) = match parse_link(url).ok_or_else(|| Error::Unsupported(url.to_string()))? {
            TikTokLink::Post { user, id } => (user, id),
            TikTokLink::Short(short) => follow_short(http, &short).await?,
        };
        // `/video/` serves photo posts' data too; `/photo/` does not.
        let page_url = format!(
            "https://www.tiktok.com/@{}/video/{id}",
            user.as_deref().unwrap_or("_")
        );
        let mut page = http.get_page(&page_url, &page_headers(None)).await?;
        if page.url.contains("/login") {
            return Err(Error::LoginRequired {
                site: SITE,
                reason: "TikTok sent the login page".to_owned(),
            });
        }
        let mut cookies = page.cookies.clone();
        if scan::script_by_id(&page.body, "__UNIVERSAL_DATA_FOR_REHYDRATION__").is_none() {
            let answer = solve_challenge(&page.body)?;
            let cookie = cookies
                .iter()
                .chain(answer.iter())
                .map(|(n, v)| format!("{n}={v}"))
                .collect::<Vec<_>>()
                .join("; ");
            page = http
                .get_page(&page_url, &page_headers(Some(&cookie)))
                .await?;
            // The answer cookies expire at once; keep only the site's own.
            cookies.retain(|(n, _)| !answer.iter().any(|(a, _)| a == n));
            for (name, value) in page.cookies.iter() {
                cookies.retain(|(n, _)| n != name);
                cookies.push((name.clone(), value.clone()));
            }
        }
        let cookie_header = cookies
            .iter()
            .map(|(n, v)| format!("{n}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        if page.status >= 400 {
            return Err(Error::Status {
                url: page.url,
                status: page.status,
            });
        }
        media_from_page(&page.body, &cookie_header)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn link(url: &str) -> Option<TikTokLink> {
        parse_link(&Url::parse(url).unwrap())
    }

    #[test]
    fn parses_links() {
        assert_eq!(
            link("https://www.tiktok.com/@hankgreen1/video/7047596209028074758?is_from_webapp=1"),
            Some(TikTokLink::Post {
                user: Some("hankgreen1".into()),
                id: "7047596209028074758".into()
            })
        );
        assert_eq!(
            link("https://www.tiktok.com/@someone/photo/7498924643227536645"),
            Some(TikTokLink::Post {
                user: Some("someone".into()),
                id: "7498924643227536645".into()
            })
        );
        assert_eq!(
            link("https://m.tiktok.com/v/7047596209028074758.html"),
            Some(TikTokLink::Post {
                user: None,
                id: "7047596209028074758".into()
            })
        );
        assert_eq!(
            link("https://www.tiktok.com/embed/v2/7047596209028074758"),
            Some(TikTokLink::Post {
                user: None,
                id: "7047596209028074758".into()
            })
        );
        assert_eq!(
            link("https://vm.tiktok.com/ZMabcdef/"),
            Some(TikTokLink::Short("https://vm.tiktok.com/ZMabcdef/".into()))
        );
        assert_eq!(
            link("https://www.tiktok.com/t/ZTabcdef/"),
            Some(TikTokLink::Short(
                "https://www.tiktok.com/t/ZTabcdef/".into()
            ))
        );
        assert_eq!(link("https://www.tiktok.com/@hankgreen1"), None);
        assert_eq!(link("https://www.tiktok.com/foryou"), None);
        assert_eq!(link("https://vm.tiktok.com/"), None);
    }

    #[test]
    fn video_post_from_fixture() {
        let media = media_from_page(&fixture("tiktok-video.html"), "tt_chain_token=abc").unwrap();
        assert_eq!(media.kind, Kind::Video);
        assert_eq!(media.id, "7000000000000000001");
        assert_eq!(
            media.url,
            "https://www.tiktok.com/@example.creator/video/7000000000000000001"
        );
        assert_eq!(
            media.author,
            Some(Author {
                name: "Example Creator".into(),
                handle: Some("example.creator".into())
            })
        );
        assert_eq!(media.title.as_deref(), Some("Example caption #tag"));
        assert_eq!(media.duration, Some(21.0));
        assert_eq!(media.items.len(), 1);
        let item = &media.items[0];
        assert_eq!(item.kind, ItemKind::Video);
        assert_eq!(item.file_name, "tiktok-7000000000000000001.mp4");
        assert_eq!(
            (item.width, item.height, item.size),
            (Some(576), Some(1024), Some(5_076_682))
        );
        let Source::Http(source) = &item.source else {
            panic!("video is one file")
        };
        assert!(
            source.url.contains("normal_540"),
            "the best H.264 rendition: {}",
            source.url
        );
        assert!(source
            .headers
            .contains(&("Cookie".into(), "tt_chain_token=abc".into())));
        assert!(source.headers.contains(&("Referer".into(), REFERER.into())));
        assert_eq!(media.expires_at, Some(1_797_515_033));
        let thumb = media.thumbnail.unwrap();
        assert_eq!(thumb.file_name, "tiktok-7000000000000000001-cover.jpg");
    }

    #[test]
    fn photo_post_from_fixture() {
        let media = media_from_page(&fixture("tiktok-photo.html"), "").unwrap();
        assert_eq!(media.kind, Kind::Photos);
        assert_eq!(media.items.len(), 4, "three photos and the music");
        let kinds: Vec<ItemKind> = media.items.iter().map(|i| i.kind).collect();
        assert_eq!(
            kinds,
            [
                ItemKind::Photo,
                ItemKind::Photo,
                ItemKind::Photo,
                ItemKind::Audio
            ]
        );
        assert_eq!(
            media.items[0].file_name,
            "tiktok-7000000000000000002-01.jpg"
        );
        assert_eq!(
            media.items[2].file_name,
            "tiktok-7000000000000000002-03.jpg"
        );
        assert_eq!(
            (media.items[0].width, media.items[0].height),
            (Some(1080), Some(1080))
        );
        assert_eq!(
            media.items[3].file_name,
            "tiktok-7000000000000000002-music.mp3"
        );
        assert_eq!(media.items[3].duration, Some(179.0));
        assert!(media.thumbnail.is_some());
    }

    #[test]
    fn unavailable_post_from_fixture() {
        let error = media_from_page(&fixture("tiktok-unavailable.html"), "").unwrap_err();
        assert!(matches!(error, Error::Unavailable { .. }), "{error}");
    }

    #[test]
    fn solves_the_proof_of_work() {
        // A challenge built here: prefix "abc", answer 4242.
        let prefix = b"abc";
        let digest = Sha256::new_with_prefix(prefix)
            .chain_update(b"4242")
            .finalize();
        let challenge = format!(
            r#"{{"v":{{"a":"{}","c":"{}","x":1}},"s":"keep"}}"#,
            STANDARD.encode(prefix),
            STANDARD.encode(digest)
        );
        let html = format!(
            r#"<p id="cs" class="{}"></p><p id="wci" class="_wafchallengeid"></p>"#,
            STANDARD.encode(challenge).trim_end_matches('=')
        );
        let cookies = solve_challenge(&html).unwrap();
        assert_eq!(cookies.len(), 1);
        assert_eq!(cookies[0].0, "_wafchallengeid");
        let answer: serde_json::Value =
            serde_json::from_slice(&STANDARD.decode(&cookies[0].1).unwrap()).unwrap();
        assert_eq!(answer["d"], STANDARD.encode(b"4242"));
        assert_eq!(answer["s"], "keep");
        assert_eq!(answer["v"]["x"], 1);
    }
}
