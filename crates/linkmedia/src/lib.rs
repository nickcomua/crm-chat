//! Link media: downloads the video, music or photos behind TikTok,
//! Instagram, YouTube Shorts and YouTube Music links.
//!
//! Design: `docs/plans/networks.md` ("Link media"). Nothing is fetched
//! until the person asks: [`recognize`] only reads the URL, [`Client::resolve`]
//! reads the site's page or API and lists the files, and
//! [`Client::download`] fetches one file into a directory.
//!
//! Each site is its own module behind the crate's `Extractor` trait:
//!
//! - `tiktok`: the web page's rehydration state (video
//!   without watermark, or a slideshow's photos and music).
//! - `instagram`: the logged-out post page (photo,
//!   collection, reel), the embed page as a fallback, and the web API with
//!   the person's session when an [`InstagramAuth`] is given.
//! - `youtube`: our own InnerTube client with clients that
//!   need neither a PO token nor the player JavaScript.
//!
//! The sites change; when they do, [`Error::Extract`] says which one.

mod de;
mod download;
mod error;
mod http;
mod instagram;
mod model;
mod mp4mux;
mod scan;
mod song;
mod tiktok;
mod youtube;

use std::path::Path;
use std::sync::Arc;

use url::Url;

pub use download::{Downloaded, Progress};
pub use error::{Error, Result};
pub use instagram::{InstagramAuth, InstagramSession};
pub use model::{Author, HttpSource, Item, ItemKind, Kind, LinkMedia, Site, Source};
pub use mp4mux::merge as merge_fragmented_mp4;
pub use song::SongDetails;

/// One site's extractor.
pub(crate) trait Extractor {
    /// Whether `url` is one of this site's media links (no network).
    fn recognizes(&self, url: &Url) -> bool;
    /// Reads the site and lists the link's media.
    async fn resolve(&self, http: &http::Http, url: &Url) -> Result<LinkMedia>;
}

fn parse_url(url: &str) -> Option<Url> {
    let trimmed = url.trim();
    let parsed = Url::parse(trimmed)
        .ok()
        .filter(|u| u.has_host())
        .or_else(|| Url::parse(&format!("https://{trimmed}")).ok())?;
    matches!(parsed.scheme(), "http" | "https").then_some(parsed)
}

/// The site of a media link this crate can download, from the URL alone.
/// `None` for anything else (a profile, a search, another site).
pub fn recognize(url: &str) -> Option<Site> {
    let url = parse_url(url)?;
    if tiktok::parse_link(&url).is_some() {
        Some(Site::TikTok)
    } else if instagram::parse_link(&url).is_some() {
        Some(Site::Instagram)
    } else {
        youtube::parse_link(&url).map(|link| link.site())
    }
}

/// Resolves links and downloads their media. Cheap to clone.
#[derive(Clone)]
pub struct Client {
    http: http::Http,
    tiktok: Arc<tiktok::TikTok>,
    instagram: Arc<instagram::Instagram>,
    youtube: Arc<youtube::YouTube>,
}

impl Client {
    /// A client without any site account.
    pub fn new() -> Result<Self> {
        Ok(Client {
            http: http::Http::new()?,
            tiktok: Arc::new(tiktok::TikTok),
            instagram: Arc::new(instagram::Instagram::new(None)),
            youtube: Arc::new(youtube::YouTube::default()),
        })
    }

    /// Uses the person's Instagram session (from the Instagram network's
    /// account) for Instagram links, falling back to the logged-out route
    /// when it has none or Instagram refuses it.
    pub fn with_instagram_auth(mut self, auth: Arc<dyn InstagramAuth>) -> Self {
        self.instagram = Arc::new(instagram::Instagram::new(Some(auth)));
        self
    }

    /// Reads the link's site and lists its media. Contacts only that site.
    pub async fn resolve(&self, url: &str) -> Result<LinkMedia> {
        let parsed = parse_url(url).ok_or_else(|| Error::Unsupported(url.to_owned()))?;
        if self.tiktok.recognizes(&parsed) {
            self.tiktok.resolve(&self.http, &parsed).await
        } else if self.instagram.recognizes(&parsed) {
            self.instagram.resolve(&self.http, &parsed).await
        } else if self.youtube.recognizes(&parsed) {
            self.youtube.resolve(&self.http, &parsed).await
        } else {
            Err(Error::Unsupported(url.to_owned()))
        }
    }

    /// A music link's title, artist, length and cover, from its site's
    /// public data (`song`). Fetches no music.
    pub async fn song_details(&self, url: &str) -> Result<SongDetails> {
        song::details(&self.http, url).await
    }

    /// The cover [`Client::song_details`] found, if there is one to show.
    pub async fn song_cover(&self, details: &SongDetails) -> Option<Vec<u8>> {
        song::cover(&self.http, details).await
    }

    /// Downloads one item (or a thumbnail) into `dir` as `item.file_name`,
    /// calling `progress` as bytes arrive.
    pub async fn download(
        &self,
        item: &Item,
        dir: &Path,
        mut progress: impl FnMut(Progress) + Send,
    ) -> Result<Downloaded> {
        download::download(&self.http, item, dir, &mut progress).await
    }

    /// Downloads item `index` of `media`, which [`Client::resolve`] read from
    /// `url`, as [`Client::download`] does. If the site refuses the address it
    /// gave, the link is asked for a new one, a few times; `media` is then
    /// the new answer.
    pub async fn download_from(
        &self,
        url: &str,
        media: &mut LinkMedia,
        index: usize,
        dir: &Path,
        mut progress: impl FnMut(Progress) + Send,
    ) -> Result<Downloaded> {
        let link = Link { client: self, url };
        download::download_from(&self.http, &link, media, index, dir, &mut progress).await
    }
}

struct Link<'a> {
    client: &'a Client,
    url: &'a str,
}

impl download::Fresh for Link<'_> {
    async fn fresh(&self) -> Result<LinkMedia> {
        self.client.youtube.forget_visitor();
        self.client.resolve(self.url).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shells run these on a multi-threaded runtime (Tauri commands).
    #[test]
    fn client_and_futures_are_send() {
        fn send<T: Send>(_: T) {}
        fn shared<T: Send + Sync + Clone>(_: &T) {}
        let client = Client::new().unwrap();
        shared(&client);
        send(client.resolve("https://youtu.be/dQw4w9WgXcQ"));
        let item = Item {
            kind: ItemKind::Photo,
            file_name: "x.jpg".into(),
            mime: "image/jpeg".into(),
            source: Source::Http(HttpSource::new("https://example.com/x.jpg")),
            size: None,
            width: None,
            height: None,
            duration: None,
        };
        send(client.download(&item, Path::new("/nonexistent"), |_| {}));
    }

    #[test]
    fn recognizes_the_four_sites() {
        let cases = [
            (
                "https://www.tiktok.com/@a/video/7047596209028074758",
                Some(Site::TikTok),
            ),
            ("vt.tiktok.com/ZSabc123/", Some(Site::TikTok)),
            (
                "https://www.instagram.com/p/BQ0eAlwhDrw/",
                Some(Site::Instagram),
            ),
            (
                "https://instagram.com/reel/Chunk8-jurw/?igsh=abc",
                Some(Site::Instagram),
            ),
            (
                "https://youtube.com/shorts/BGQWPY4IigY?si=x",
                Some(Site::YouTube),
            ),
            (
                "https://music.youtube.com/watch?v=lYBUbBu4W08&si=x",
                Some(Site::YouTubeMusic),
            ),
            ("https://youtu.be/dQw4w9WgXcQ", Some(Site::YouTube)),
            ("https://www.youtube.com/@channel", None),
            ("https://www.instagram.com/nasa/", None),
            ("https://example.com/video.mp4", None),
            ("not a url", None),
        ];
        for (url, site) in cases {
            assert_eq!(recognize(url), site, "{url}");
        }
    }
}
