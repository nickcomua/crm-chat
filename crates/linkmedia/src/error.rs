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
    #[error("{} answered HTTP {status}", host(url))]
    Status { url: String, status: u16 },
    #[error("HTTP: {}", without_queries(&.0.to_string()))]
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

/// The host alone: a stream's address is long, and names the person's own
/// address on the internet.
fn host(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| "the site".to_owned())
}

/// `text` with every address in it cut at its `?`, for the same reason.
fn without_queries(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut address = false;
    let mut query = false;
    for (at, c) in text.char_indices() {
        if text[at..].starts_with("https://") || text[at..].starts_with("http://") {
            address = true;
        } else if c.is_whitespace() || c == ')' || c == '"' {
            address = false;
            query = false;
        }
        query |= address && c == '?';
        if !query {
            out.push(c);
        }
    }
    out
}

impl Error {
    /// The site gave this address out and then does not serve it: asked
    /// anew it gives another, which may work.
    pub(crate) fn address_refused(&self) -> bool {
        matches!(
            self,
            Error::Status {
                status: 401 | 403 | 404 | 410,
                ..
            }
        )
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

pub(crate) fn extract(site: Site, detail: impl Into<String>) -> Error {
    Error::Extract {
        site,
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str =
        "https://rr7---sn-x.googlevideo.com/videoplayback?expire=1&ip=192.0.2.7&id=o-A";

    #[test]
    fn no_error_shows_an_addresss_query() {
        let refused = Error::Status {
            url: STREAM.to_owned(),
            status: 403,
        };
        assert_eq!(
            refused.to_string(),
            "rr7---sn-x.googlevideo.com answered HTTP 403"
        );
        assert_eq!(
            without_queries(&format!("error sending request for url ({STREAM}): timed out? yes")),
            "error sending request for url (https://rr7---sn-x.googlevideo.com/videoplayback): timed out? yes"
        );
    }
}
