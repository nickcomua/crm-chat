use crate::model::Site;
use crm_chat_chrome_net::wreq;

/// Why a link could not be resolved or downloaded.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Not a TikTok, Instagram, YouTube Shorts or YouTube Music media link.
    #[error("not a supported media link: {0}")]
    Unsupported(String),
    /// The post is gone, private, region-blocked or otherwise refused.
    #[error("{site}: not available: {reason}")]
    Unavailable { site: Site, reason: String },
    /// The site only shows it to a signed-in account (or rate-limited the
    /// logged-out route).
    #[error("{site}: needs a signed-in account: {reason}")]
    LoginRequired { site: Site, reason: String },
    /// The page or API no longer has the shape this extractor expects: the
    /// site changed and the extractor needs fixing.
    #[error("{site}: unexpected response (the site may have changed): {detail}")]
    Extract { site: Site, detail: String },
    /// An HTTP status the request did not expect.
    #[error("{url} answered HTTP {status}")]
    Status { url: String, status: u16 },
    #[error("HTTP: {0}")]
    Http(#[from] wreq::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// A request this crate built was invalid (a header from a site's data).
    #[error("bad request: {0}")]
    Request(String),
    /// Joining the video and audio streams failed.
    #[error("MP4: {0}")]
    Mux(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

pub(crate) fn extract(site: Site, detail: impl Into<String>) -> Error {
    Error::Extract {
        site,
        detail: detail.into(),
    }
}
