//! Instagram: one photo, a collection (carousel: every photo and video in
//! order) or a reel.
//!
//! Routes, in order:
//!
//! 1. With the person's session ([`InstagramAuth`]): the web API
//!    `/api/v1/media/{pk}/info/`, as Instagram's web client calls it.
//! 2. Logged out: the post page, whose server-rendered Relay data carries
//!    `xig_polaris_media.if_not_gated_logged_out` in the same shape as the
//!    API's media (as yt-dlp reads it when it cannot use the GraphQL API).
//! 3. The embed page's `contextJSON` (the older GraphQL shape), used when
//!    Instagram rate-limits the post page to a login wall. It has no video
//!    for some reels (`copyright_blocked`).
//!
//! The CDN serves media without cookies; the Referer is sent anyway.

use serde::Deserialize;
use url::Url;

use crate::de;
use crate::error::{extract, Error, Result};
use crate::http::{Http, BROWSER_UA, NAVIGATE};
use crate::model::{
    extension, image_mime, Author, HttpSource, Item, ItemKind, Kind, LinkMedia, Site,
};
use crate::scan;
use crate::Extractor;

const SITE: Site = Site::Instagram;
const REFERER: &str = "https://www.instagram.com/";
/// The web client's application id (`X-IG-App-ID`).
const WEB_APP_ID: &str = "936619743392459";

/// Supplies the person's Instagram web session, when the app has an
/// Instagram account. The Instagram network crate implements this; this
/// crate does not depend on it.
pub trait InstagramAuth: Send + Sync {
    /// The current session, or `None` to use the logged-out route.
    fn session(&self) -> Option<InstagramSession>;
}

/// A signed-in Instagram web session.
#[derive(Clone)]
pub struct InstagramSession {
    /// `Cookie` header value for www.instagram.com, with at least
    /// `sessionid`, `csrftoken` and `ds_user_id`.
    pub cookies: String,
    /// The User-Agent the session was made with, if the account keeps one.
    pub user_agent: Option<String>,
}

impl InstagramSession {
    /// The `csrftoken` cookie, sent back as `X-CSRFToken`.
    pub fn csrf_token(&self) -> Option<&str> {
        self.cookies.split(';').find_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            (name == "csrftoken").then_some(value)
        })
    }
}

impl std::fmt::Debug for InstagramSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstagramSession")
            .field("cookies", &"<redacted>")
            .field("user_agent", &self.user_agent)
            .finish()
    }
}

impl InstagramAuth for InstagramSession {
    fn session(&self) -> Option<InstagramSession> {
        Some(self.clone())
    }
}

/// An Instagram link, parsed without contacting Instagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InstagramLink {
    /// A post by shortcode; `reel` for `/reel/` and `/reels/` links.
    Post { code: String, reel: bool },
    /// An `instagram.com/share/…` link that redirects to a post.
    Share(String),
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn is_code(s: &str) -> bool {
    s.len() >= 5 && s.bytes().all(|b| ALPHABET.contains(&b))
}

pub(crate) fn parse_link(url: &Url) -> Option<InstagramLink> {
    let host = url.host_str()?.to_ascii_lowercase();
    if !matches!(
        host.as_str(),
        "instagram.com" | "www.instagram.com" | "m.instagram.com" | "instagr.am" | "www.instagr.am"
    ) {
        return None;
    }
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let post = |kind: &str, code: &str| {
        is_code(code).then(|| InstagramLink::Post {
            code: code.to_owned(),
            reel: matches!(kind, "reel" | "reels"),
        })
    };
    match segments.as_slice() {
        ["share", ..] if segments.len() >= 2 => Some(InstagramLink::Share(url.to_string())),
        [kind @ ("p" | "reel" | "reels" | "tv"), code, ..] => post(kind, code),
        [_user, kind @ ("p" | "reel" | "reels" | "tv"), code, ..] => post(kind, code),
        _ => None,
    }
}

/// The numeric media id (`pk`) behind a shortcode. Private posts' codes
/// carry 28 extra characters after the id.
pub(crate) fn shortcode_to_pk(code: &str) -> Option<u128> {
    let code = if code.len() > 28 {
        &code[..code.len() - 28]
    } else {
        code
    };
    code.bytes().try_fold(0u128, |n, b| {
        let digit = ALPHABET.iter().position(|a| *a == b)? as u128;
        n.checked_mul(64)?.checked_add(digit)
    })
}

// ---- The web API's media (also the logged-out page's) ----

#[derive(Deserialize)]
struct MediaInfo {
    #[serde(default)]
    items: Vec<Media>,
}

/// `xig_polaris_media` on the logged-out post page.
#[derive(Deserialize)]
struct PolarisMedia {
    #[serde(deserialize_with = "de::id_string")]
    #[allow(dead_code)]
    pk: String,
    #[allow(dead_code)]
    code: String,
    /// Null when Instagram gates the post (age, region, private).
    if_not_gated_logged_out: Option<Media>,
}

#[derive(Deserialize)]
struct Media {
    code: Option<String>,
    #[serde(default)]
    media_type: u8,
    product_type: Option<String>,
    image_versions2: Option<ImageVersions>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    original_width: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    original_height: Option<u32>,
    video_versions: Option<Vec<VideoVersion>>,
    #[serde(default, deserialize_with = "de::opt_f64")]
    video_duration: Option<f64>,
    video_dash_manifest: Option<String>,
    carousel_media: Option<Vec<Media>>,
    caption: Option<Caption>,
    user: Option<User>,
}

#[derive(Deserialize)]
struct ImageVersions {
    #[serde(default)]
    candidates: Vec<Candidate>,
}

#[derive(Deserialize)]
struct Candidate {
    url: String,
    #[serde(default, deserialize_with = "de::opt_u32")]
    width: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    height: Option<u32>,
}

#[derive(Deserialize)]
struct VideoVersion {
    url: String,
    #[serde(default, deserialize_with = "de::opt_u32")]
    width: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    height: Option<u32>,
}

#[derive(Deserialize)]
struct Caption {
    #[serde(default, deserialize_with = "de::null_string")]
    text: String,
}

#[derive(Deserialize)]
struct User {
    #[serde(default, deserialize_with = "de::null_string")]
    username: String,
    full_name: Option<String>,
}

// ---- The embed page's GraphQL media ----

#[derive(Deserialize)]
struct EmbedContext {
    context: Option<EmbedMeta>,
    gql_data: Option<GqlData>,
}

#[derive(Deserialize)]
struct EmbedMeta {
    #[serde(default)]
    copyright_blocked: bool,
}

#[derive(Deserialize)]
struct GqlData {
    shortcode_media: Option<ShortcodeMedia>,
}

#[derive(Deserialize)]
struct ShortcodeMedia {
    #[serde(default, deserialize_with = "de::null_string")]
    shortcode: String,
    #[serde(rename = "__typename", default, deserialize_with = "de::null_string")]
    typename: String,
    display_url: Option<String>,
    dimensions: Option<Dimensions>,
    #[serde(default)]
    is_video: bool,
    video_url: Option<String>,
    #[serde(default, deserialize_with = "de::opt_f64")]
    video_duration: Option<f64>,
    owner: Option<User>,
    edge_media_to_caption: Option<Edges<Caption>>,
    edge_sidecar_to_children: Option<Edges<ShortcodeMedia>>,
}

#[derive(Deserialize)]
struct Dimensions {
    #[serde(default, deserialize_with = "de::opt_u32")]
    width: Option<u32>,
    #[serde(default, deserialize_with = "de::opt_u32")]
    height: Option<u32>,
}

#[derive(Deserialize)]
struct Edges<T> {
    #[serde(default = "Vec::new")]
    edges: Vec<Edge<T>>,
}

#[derive(Deserialize)]
struct Edge<T> {
    node: T,
}

// ---- Building LinkMedia ----

fn photo_item(url: &str, width: Option<u32>, height: Option<u32>, stem: &str) -> Item {
    let mime = image_mime(url);
    Item {
        kind: ItemKind::Photo,
        file_name: format!("{stem}.{}", extension(mime)),
        mime: mime.to_owned(),
        source: HttpSource::new(url).header("Referer", REFERER).into(),
        size: None,
        width,
        height,
        duration: None,
    }
}

fn video_item(
    url: &str,
    width: Option<u32>,
    height: Option<u32>,
    duration: Option<f64>,
    stem: &str,
) -> Item {
    Item {
        kind: ItemKind::Video,
        file_name: format!("{stem}.mp4"),
        mime: "video/mp4".to_owned(),
        source: HttpSource::new(url).header("Referer", REFERER).into(),
        size: None,
        width,
        height,
        duration,
    }
}

/// Seconds from an MPD's `mediaPresentationDuration="PT0H0M4.967S"`.
fn dash_duration(mpd: &str) -> Option<f64> {
    let marker = "mediaPresentationDuration=\"";
    let start = mpd.find(marker)? + marker.len();
    let value = &mpd[start..start + mpd[start..].find('"')?];
    let mut rest = value.strip_prefix("PT")?;
    let mut seconds = 0.0;
    for (unit, scale) in [('H', 3600.0), ('M', 60.0), ('S', 1.0)] {
        if let Some((number, after)) = rest.split_once(unit) {
            seconds += number.parse::<f64>().ok()? * scale;
            rest = after;
        }
    }
    Some(seconds)
}

impl Media {
    fn duration(&self) -> Option<f64> {
        self.video_duration
            .or_else(|| dash_duration(self.video_dash_manifest.as_deref()?))
            .filter(|d| *d > 0.0)
    }

    fn is_video(&self) -> bool {
        self.media_type == 2
            || (self.media_type == 0 && self.video_versions.as_ref().is_some_and(|v| !v.is_empty()))
    }

    /// The largest picture (the first candidate when sizes are missing).
    fn best_image(&self) -> Option<Item> {
        let candidates = &self.image_versions2.as_ref()?.candidates;
        let best = candidates
            .iter()
            .enumerate()
            .max_by_key(|(i, c)| (c.width.unwrap_or(0), std::cmp::Reverse(*i)))?
            .1;
        let (width, height) = match (best.width, best.height) {
            (Some(w), Some(h)) => (Some(w), Some(h)),
            _ => (self.original_width, self.original_height),
        };
        Some(photo_item(&best.url, width, height, ""))
    }

    fn item(&self, stem: &str) -> Option<Item> {
        if self.is_video() {
            let versions = self.video_versions.as_ref()?;
            let best = versions
                .iter()
                .enumerate()
                .max_by_key(|(i, v)| {
                    (
                        u64::from(v.width.unwrap_or(0)) * u64::from(v.height.unwrap_or(0)),
                        std::cmp::Reverse(*i),
                    )
                })?
                .1;
            let (width, height) = match (best.width, best.height) {
                (Some(w), Some(h)) => (Some(w), Some(h)),
                _ => (self.original_width, self.original_height),
            };
            Some(video_item(&best.url, width, height, self.duration(), stem))
        } else {
            let mut item = self.best_image()?;
            item.file_name = format!("{stem}{}", item.file_name);
            Some(item)
        }
    }
}

fn renamed(mut item: Item, stem: &str) -> Item {
    item.file_name = format!("{stem}{}", item.file_name);
    item
}

fn author(user: Option<User>) -> Option<Author> {
    let user = user?;
    let handle = (!user.username.is_empty()).then_some(user.username);
    let name = match user.full_name.filter(|n| !n.trim().is_empty()) {
        Some(name) => name,
        None => handle.clone()?,
    };
    Some(Author { name, handle })
}

fn caption(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

fn post_url(code: &str, reel: bool) -> String {
    if reel {
        format!("https://www.instagram.com/reel/{code}/")
    } else {
        format!("https://www.instagram.com/p/{code}/")
    }
}

/// Builds the link's media from the API's media shape.
fn media_from_api(media: Media, code: &str) -> Result<LinkMedia> {
    let code = media.code.clone().unwrap_or_else(|| code.to_owned());
    let stem = format!("instagram-{code}");
    let (kind, items, duration) =
        if let Some(children) = media.carousel_media.as_ref().filter(|c| !c.is_empty()) {
            let items: Vec<Item> = children
                .iter()
                .enumerate()
                .filter_map(|(i, child)| child.item(&format!("{stem}-{:02}", i + 1)))
                .collect();
            (Kind::Photos, items, None)
        } else if media.is_video() {
            (
                Kind::Video,
                media.item(&stem).into_iter().collect(),
                media.duration(),
            )
        } else {
            (Kind::Photos, media.item(&stem).into_iter().collect(), None)
        };
    if items.is_empty() {
        return Err(extract(SITE, "post without media URLs"));
    }
    let thumbnail = media
        .best_image()
        .or_else(|| media.carousel_media.as_ref()?.first()?.best_image())
        .map(|item| renamed(item, &format!("{stem}-cover")));
    let reel = media.product_type.as_deref() == Some("clips");
    Ok(LinkMedia {
        site: SITE,
        url: post_url(&code, reel),
        id: code,
        kind,
        title: caption(media.caption.map(|c| c.text)),
        author: author(media.user),
        duration,
        items,
        thumbnail,
        expires_at: None,
    })
}

/// Builds the link's media from the embed page's GraphQL shape.
fn media_from_embed(context: EmbedContext, code: &str) -> Result<LinkMedia> {
    let blocked = context.context.is_some_and(|c| c.copyright_blocked);
    let media = context
        .gql_data
        .and_then(|d| d.shortcode_media)
        .ok_or_else(|| Error::LoginRequired {
            site: SITE,
            reason: "the embed page has no post data".to_owned(),
        })?;
    let code = if media.shortcode.is_empty() {
        code.to_owned()
    } else {
        media.shortcode.clone()
    };
    let stem = format!("instagram-{code}");
    let item = |node: &ShortcodeMedia, stem: &str| -> Option<Item> {
        let (width, height) = node
            .dimensions
            .as_ref()
            .map_or((None, None), |d| (d.width, d.height));
        if node.is_video {
            node.video_url
                .as_deref()
                .map(|url| video_item(url, width, height, node.video_duration, stem))
        } else {
            node.display_url
                .as_deref()
                .map(|url| renamed(photo_item(url, width, height, ""), stem))
        }
    };
    let children = media
        .edge_sidecar_to_children
        .as_ref()
        .map(|e| e.edges.as_slice())
        .unwrap_or_default();
    let (kind, items, duration) = if media.typename == "GraphSidecar" || !children.is_empty() {
        let items: Vec<Item> = children
            .iter()
            .enumerate()
            .filter_map(|(i, edge)| item(&edge.node, &format!("{stem}-{:02}", i + 1)))
            .collect();
        (Kind::Photos, items, None)
    } else if media.is_video {
        (
            Kind::Video,
            item(&media, &stem).into_iter().collect(),
            media.video_duration,
        )
    } else {
        (
            Kind::Photos,
            item(&media, &stem).into_iter().collect(),
            None,
        )
    };
    if items.is_empty() {
        return Err(if media.is_video || blocked {
            Error::LoginRequired {
                site: SITE,
                reason: "the embed page hides this video".to_owned(),
            }
        } else {
            extract(SITE, "embed without media URLs")
        });
    }
    let thumbnail = media.display_url.as_deref().map(|url| {
        let (width, height) = media
            .dimensions
            .as_ref()
            .map_or((None, None), |d| (d.width, d.height));
        renamed(photo_item(url, width, height, ""), &format!("{stem}-cover"))
    });
    let title = caption(
        media
            .edge_media_to_caption
            .and_then(|e| e.edges.into_iter().next())
            .map(|e| e.node.text),
    );
    Ok(LinkMedia {
        site: SITE,
        url: post_url(&code, media.is_video),
        id: code,
        kind,
        title,
        author: author(media.owner),
        duration,
        items,
        thumbnail,
        expires_at: None,
    })
}

fn is_login_page(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| u.path().starts_with("/accounts/login") || u.path() == "/")
}

/// The logged-out post page's media.
fn media_from_page(html: &str, code: &str) -> Result<LinkMedia> {
    let Some(polaris) = scan::json_after::<PolarisMedia>(html, "\"xig_polaris_media\":") else {
        // The error page Instagram renders for a missing or removed post.
        return Err(if html.contains("PolarisErrorRoot") {
            no_such_post()
        } else {
            extract(SITE, "no xig_polaris_media in the post page")
        });
    };
    let polaris = polaris?;
    let media = polaris
        .if_not_gated_logged_out
        .ok_or_else(|| Error::LoginRequired {
            site: SITE,
            reason: "Instagram shows this post only to signed-in accounts".to_owned(),
        })?;
    media_from_api(media, code)
}

fn no_such_post() -> Error {
    Error::Unavailable {
        site: SITE,
        reason: "no public post with this link (removed, private or mistyped)".to_owned(),
    }
}

fn embed_context(html: &str) -> Result<EmbedContext> {
    let json: Option<String> = scan::json_after(html, "\"contextJSON\":")
        .ok_or_else(|| extract(SITE, "no contextJSON in the embed page"))??;
    // A broken embed (missing post) carries `"contextJSON":null`.
    let json = json.ok_or_else(no_such_post)?;
    Ok(serde_json::from_str(&json)?)
}

pub(crate) struct Instagram {
    auth: Option<std::sync::Arc<dyn InstagramAuth>>,
}

impl Instagram {
    pub(crate) fn new(auth: Option<std::sync::Arc<dyn InstagramAuth>>) -> Self {
        Instagram { auth }
    }

    async fn via_api(
        &self,
        http: &Http,
        session: &InstagramSession,
        code: &str,
        reel: bool,
    ) -> Result<LinkMedia> {
        let pk = shortcode_to_pk(code).ok_or_else(|| Error::Unsupported(code.to_owned()))?;
        let referer = post_url(code, reel);
        let mut headers = vec![
            (
                "User-Agent",
                session.user_agent.as_deref().unwrap_or(BROWSER_UA),
            ),
            ("Accept", "*/*"),
            ("Accept-Language", "en-US,en;q=0.9"),
            ("Cookie", session.cookies.as_str()),
            ("X-IG-App-ID", WEB_APP_ID),
            ("X-ASBD-ID", "359341"),
            ("X-IG-WWW-Claim", "0"),
            ("X-Requested-With", "XMLHttpRequest"),
            ("Referer", referer.as_str()),
            ("Sec-Fetch-Dest", "empty"),
            ("Sec-Fetch-Mode", "cors"),
            ("Sec-Fetch-Site", "same-origin"),
        ];
        if let Some(token) = session.csrf_token() {
            headers.push(("X-CSRFToken", token));
        }
        let url = format!("https://www.instagram.com/api/v1/media/{pk}/info/");
        let page = http.get_page(&url, &headers).await?;
        if is_login_page(&page.url) || page.status == 401 || page.status == 403 {
            return Err(Error::LoginRequired {
                site: SITE,
                reason: "Instagram refused the account's session".to_owned(),
            });
        }
        if page.status == 404 || page.status == 400 {
            return Err(Error::Unavailable {
                site: SITE,
                reason: format!("the API answered HTTP {}", page.status),
            });
        }
        if page.status >= 300 {
            return Err(Error::Status {
                url,
                status: page.status,
            });
        }
        let info: MediaInfo = serde_json::from_str(&page.body)?;
        let media = info
            .items
            .into_iter()
            .next()
            .ok_or_else(|| Error::Unavailable {
                site: SITE,
                reason: "the API returned no media".to_owned(),
            })?;
        media_from_api(media, code)
    }

    async fn via_page(&self, http: &Http, code: &str, reel: bool) -> Result<LinkMedia> {
        let mut headers = vec![("User-Agent", BROWSER_UA)];
        headers.extend_from_slice(NAVIGATE);
        let page = http.get_page(&post_url(code, reel), &headers).await?;
        if page.status == 404 {
            return Err(Error::Unavailable {
                site: SITE,
                reason: "no such post".to_owned(),
            });
        }
        if is_login_page(&page.url) {
            return Err(Error::LoginRequired {
                site: SITE,
                reason: "Instagram sent the login page (rate limit for logged-out visits, or a private post)".to_owned(),
            });
        }
        media_from_page(&page.body, code)
    }

    async fn via_embed(&self, http: &Http, code: &str) -> Result<LinkMedia> {
        let headers = [
            ("User-Agent", BROWSER_UA),
            (
                "Accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            ),
            ("Accept-Language", "en-US,en;q=0.9"),
            ("Sec-Fetch-Dest", "iframe"),
            ("Sec-Fetch-Mode", "navigate"),
            ("Sec-Fetch-Site", "cross-site"),
        ];
        let page = http
            .get_page(
                &format!("https://www.instagram.com/p/{code}/embed/captioned/"),
                &headers,
            )
            .await?;
        if page.status == 404 {
            return Err(Error::Unavailable {
                site: SITE,
                reason: "no such post".to_owned(),
            });
        }
        media_from_embed(embed_context(&page.body)?, code)
    }
}

impl Extractor for Instagram {
    fn recognizes(&self, url: &Url) -> bool {
        parse_link(url).is_some()
    }

    async fn resolve(&self, http: &Http, url: &Url) -> Result<LinkMedia> {
        let (code, reel) =
            match parse_link(url).ok_or_else(|| Error::Unsupported(url.to_string()))? {
                InstagramLink::Post { code, reel } => (code, reel),
                InstagramLink::Share(share) => {
                    let mut headers = vec![("User-Agent", BROWSER_UA)];
                    headers.extend_from_slice(NAVIGATE);
                    let page = http.get_page(&share, &headers).await?;
                    match Url::parse(&page.url).ok().as_ref().and_then(parse_link) {
                        Some(InstagramLink::Post { code, reel }) => (code, reel),
                        _ => {
                            return Err(Error::Unavailable {
                                site: SITE,
                                reason: format!(
                                    "the share link does not lead to a post (ended at {})",
                                    page.url
                                ),
                            })
                        }
                    }
                }
            };
        if let Some(session) = self.auth.as_ref().and_then(|auth| auth.session()) {
            match self.via_api(http, &session, &code, reel).await {
                Ok(media) => return Ok(media),
                Err(error @ Error::Unavailable { .. }) => return Err(error),
                // A refused or broken session: try the logged-out routes.
                Err(_) => {}
            }
        }
        match self.via_page(http, &code, reel).await {
            Ok(media) => Ok(media),
            Err(page_error @ (Error::LoginRequired { .. } | Error::Extract { .. })) => self
                .via_embed(http, &code)
                .await
                .map_err(|embed_error| match embed_error {
                    Error::LoginRequired { .. } | Error::Extract { .. } => page_error,
                    other => other,
                }),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn fixture(name: &str) -> String {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn link(url: &str) -> Option<InstagramLink> {
        parse_link(&Url::parse(url).unwrap())
    }

    fn url_of(item: &Item) -> &str {
        match &item.source {
            Source::Http(source) => &source.url,
            Source::Muxed { .. } => panic!("Instagram items are single files"),
        }
    }

    #[test]
    fn parses_links() {
        let post = |code: &str, reel| {
            Some(InstagramLink::Post {
                code: code.into(),
                reel,
            })
        };
        assert_eq!(
            link("https://www.instagram.com/p/BQ0eAlwhDrw/"),
            post("BQ0eAlwhDrw", false)
        );
        assert_eq!(
            link("https://instagram.com/reel/Chunk8-jurw/?igsh=MWQ1"),
            post("Chunk8-jurw", true)
        );
        assert_eq!(
            link("https://www.instagram.com/reels/Chunk8-jurw/"),
            post("Chunk8-jurw", true)
        );
        assert_eq!(
            link("https://www.instagram.com/tv/BkfuX9UB-eK/"),
            post("BkfuX9UB-eK", false)
        );
        assert_eq!(
            link("https://www.instagram.com/nasa/p/BYEswcABpQZ/"),
            post("BYEswcABpQZ", false)
        );
        assert_eq!(
            link("https://instagr.am/p/BYEswcABpQZ"),
            post("BYEswcABpQZ", false)
        );
        assert_eq!(
            link("https://www.instagram.com/share/reel/BAabc123/"),
            Some(InstagramLink::Share(
                "https://www.instagram.com/share/reel/BAabc123/".into()
            ))
        );
        assert_eq!(link("https://www.instagram.com/nasa/"), None);
        assert_eq!(link("https://www.instagram.com/explore/tags/cats/"), None);
        assert_eq!(link("https://example.com/p/BQ0eAlwhDrw/"), None);
    }

    #[test]
    fn shortcodes_map_to_media_ids() {
        assert_eq!(
            shortcode_to_pk("Chunk8-jurw"),
            Some(2_913_440_072_144_448_240)
        );
        assert_eq!(
            shortcode_to_pk("BQ0eAlwhDrw"),
            Some(1_455_920_561_485_265_648)
        );
        assert_eq!(
            shortcode_to_pk("BYEswcABpQZ"),
            Some(1_586_589_811_387_831_321)
        );
        assert_eq!(shortcode_to_pk("bad!"), None);
    }

    #[test]
    fn photo_post_from_page_fixture() {
        let media = media_from_page(&fixture("instagram-photo.html"), "BYEswcABpQZ").unwrap();
        assert_eq!(media.kind, Kind::Photos);
        assert_eq!(media.url, "https://www.instagram.com/p/BYEswcABpQZ/");
        assert_eq!(media.items.len(), 1);
        let item = &media.items[0];
        assert_eq!(item.kind, ItemKind::Photo);
        assert_eq!(item.file_name, "instagram-BYEswcABpQZ.jpg");
        assert_eq!((item.width, item.height), (Some(1080), Some(1080)));
        assert!(url_of(item).contains("full-size"), "{}", url_of(item));
        assert_eq!(
            media.author,
            Some(Author {
                name: "example.account".into(),
                handle: Some("example.account".into())
            })
        );
        assert_eq!(media.title.as_deref(), Some("Example caption of a photo."));
    }

    #[test]
    fn carousel_from_page_fixture() {
        let media = media_from_page(&fixture("instagram-carousel.html"), "BQ0eAlwhDrw").unwrap();
        assert_eq!(media.kind, Kind::Photos);
        let kinds: Vec<ItemKind> = media.items.iter().map(|i| i.kind).collect();
        assert_eq!(kinds, [ItemKind::Video, ItemKind::Photo, ItemKind::Video]);
        let names: Vec<&str> = media.items.iter().map(|i| i.file_name.as_str()).collect();
        assert_eq!(
            names,
            [
                "instagram-BQ0eAlwhDrw-01.mp4",
                "instagram-BQ0eAlwhDrw-02.jpg",
                "instagram-BQ0eAlwhDrw-03.mp4"
            ]
        );
        assert_eq!(
            (media.items[0].width, media.items[0].height),
            (Some(640), Some(640))
        );
        assert_eq!(
            media.thumbnail.as_ref().unwrap().file_name,
            "instagram-BQ0eAlwhDrw-cover.jpg"
        );
    }

    #[test]
    fn reel_from_page_fixture() {
        let media = media_from_page(&fixture("instagram-reel.html"), "Chunk8-jurw").unwrap();
        assert_eq!(media.kind, Kind::Video);
        assert_eq!(media.url, "https://www.instagram.com/reel/Chunk8-jurw/");
        assert_eq!(media.items.len(), 1);
        assert_eq!(media.items[0].file_name, "instagram-Chunk8-jurw.mp4");
        assert_eq!(
            (media.items[0].width, media.items[0].height),
            (Some(720), Some(1280))
        );
        assert_eq!(media.duration, Some(4.967), "from the DASH manifest");
    }

    #[test]
    fn gated_post_needs_login() {
        let html = r#"<script type="application/json" data-sjs>{"x":{"xig_polaris_media":{"pk":"1","code":"abcde","if_not_gated_logged_out":null}}}</script>"#;
        assert!(matches!(
            media_from_page(html, "abcde"),
            Err(Error::LoginRequired { .. })
        ));
    }

    #[test]
    fn carousel_from_embed_fixture() {
        let media = media_from_embed(
            embed_context(&fixture("instagram-embed.html")).unwrap(),
            "BQ0eAlwhDrw",
        )
        .unwrap();
        assert_eq!(media.kind, Kind::Photos);
        assert_eq!(media.items.len(), 3);
        assert!(media.items.iter().all(|i| i.kind == ItemKind::Video));
        assert_eq!(media.items[1].file_name, "instagram-BQ0eAlwhDrw-02.mp4");
        assert_eq!(
            media.author.as_ref().and_then(|a| a.handle.as_deref()),
            Some("example.account")
        );
    }

    #[test]
    fn api_media_from_fixture() {
        let info: MediaInfo = serde_json::from_str(&fixture("instagram-api-media.json")).unwrap();
        let media = media_from_api(info.items.into_iter().next().unwrap(), "BQ0eAlwhDrw").unwrap();
        assert_eq!(media.kind, Kind::Photos);
        assert_eq!(media.items.len(), 2);
        assert_eq!(media.items[0].kind, ItemKind::Photo);
        assert_eq!(media.items[1].kind, ItemKind::Video);
        assert_eq!(
            media.author,
            Some(Author {
                name: "Example Account".into(),
                handle: Some("example.account".into())
            })
        );
    }

    #[test]
    fn missing_post_is_unavailable() {
        let page = r#"<script type="application/json" data-sjs>{"require":[["PolarisErrorRoot","x"]]}</script>"#;
        assert!(matches!(
            media_from_page(page, "AAAAAAAAAAA"),
            Err(Error::Unavailable { .. })
        ));
        let embed = r#"<script>{"require":[["PolarisEmbedSimple","init",[],[{"contextJSON":null}]]]}</script>"#;
        assert!(matches!(
            embed_context(embed),
            Err(Error::Unavailable { .. })
        ));
        assert!(matches!(
            media_from_page("<html></html>", "AAAAAAAAAAA"),
            Err(Error::Extract { .. })
        ));
    }

    #[test]
    fn reads_dash_durations() {
        assert_eq!(
            dash_duration(r#"<MPD mediaPresentationDuration="PT0H0M4.967S">"#),
            Some(4.967)
        );
        assert_eq!(
            dash_duration(r#"<MPD mediaPresentationDuration="PT1M30S">"#),
            Some(90.0)
        );
        assert_eq!(dash_duration("<MPD>"), None);
    }

    #[test]
    fn session_debug_hides_cookies() {
        let session = InstagramSession {
            cookies: "sessionid=secret; csrftoken=tok; ds_user_id=1".into(),
            user_agent: None,
        };
        assert_eq!(session.csrf_token(), Some("tok"));
        assert!(!format!("{session:?}").contains("secret"));
    }
}
