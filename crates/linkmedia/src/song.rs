//! What a music link is called: title, artist, length and cover, from the
//! music sites' public data (oEmbed, the iTunes lookup, Deezer's API, or the
//! page's own Open Graph tags). For the music library's link entries: the
//! link is kept with these, and no music is fetched here.
//!
//! As everywhere in this crate nothing is fetched until the person asks.
//! Only the sites below are asked, each by a link to it.

use futures_util::StreamExt as _;
use serde_json::Value;
use url::Url;

use crate::error::{Error, Result};
use crate::http::{Http, NAVIGATE};
use crate::{parse_url, scan};

/// A cover larger than this is left out.
const MAX_COVER: usize = 4 * 1024 * 1024;

/// A music link's details. Empty where the site says nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SongDetails {
    pub title: String,
    pub artist: String,
    /// Seconds, 0 when unknown.
    pub duration: f64,
    /// Where the cover is (JPEG, PNG or WebP).
    pub cover_url: Option<String>,
}

/// The sites whose links may be asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Service {
    YouTube,
    Spotify,
    SoundCloud,
    Apple,
    Deezer,
    /// Tidal and Bandcamp: the page's Open Graph tags.
    Page,
}

fn service(url: &Url) -> Option<Service> {
    let host = url.host_str()?.to_ascii_lowercase();
    let is = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    if is("youtube.com") || is("youtu.be") {
        Some(Service::YouTube)
    } else if host == "open.spotify.com" {
        Some(Service::Spotify)
    } else if is("soundcloud.com") {
        Some(Service::SoundCloud)
    } else if host == "music.apple.com" {
        Some(Service::Apple)
    } else if is("deezer.com") {
        Some(Service::Deezer)
    } else if is("tidal.com") || is("bandcamp.com") {
        Some(Service::Page)
    } else {
        None
    }
}

/// Reads a music link's details from its site.
pub(crate) async fn details(http: &Http, url: &str) -> Result<SongDetails> {
    let parsed = parse_url(url).ok_or_else(|| Error::Unsupported(url.to_owned()))?;
    let service = service(&parsed).ok_or_else(|| Error::Unsupported(url.to_owned()))?;
    let found = match service {
        Service::YouTube => {
            // oEmbed knows youtube.com's own form, not YouTube Music's.
            let mut watch = parsed.clone();
            if watch.host_str() == Some("music.youtube.com") {
                let _ = watch.set_host(Some("www.youtube.com"));
            }
            let api = oembed("https://www.youtube.com/oembed", &watch);
            youtube(&json(http, &api).await?)
        }
        Service::Spotify => {
            let mut found =
                named(&json(http, &oembed("https://open.spotify.com/oembed", &parsed)).await?);
            // oEmbed leaves the artist out; the embed page has it.
            if let Some(embed) = spotify_embed(&parsed) {
                if let Ok(body) = page(http, &embed).await {
                    spotify(&body, &mut found);
                }
            }
            found
        }
        Service::SoundCloud => {
            soundcloud(&json(http, &oembed("https://soundcloud.com/oembed", &parsed)).await?)
        }
        Service::Apple => {
            let id = apple_id(&parsed).ok_or_else(|| Error::Unsupported(url.to_owned()))?;
            let mut api = "https://itunes.apple.com/lookup"
                .parse::<Url>()
                .expect("a constant");
            api.query_pairs_mut().append_pair("id", &id);
            if let Some(country) = parsed.path_segments().and_then(|mut parts| parts.next()) {
                if country.len() == 2 && country.chars().all(|c| c.is_ascii_alphabetic()) {
                    api.query_pairs_mut().append_pair("country", country);
                }
            }
            apple(&json(http, api.as_str()).await?)
        }
        Service::Deezer => match deezer_track(&parsed) {
            Some(id) => deezer(&json(http, &format!("https://api.deezer.com/track/{id}")).await?),
            // An album, or a short link: its page.
            None => tagged(&page(http, parsed.as_str()).await?),
        },
        Service::Page => tagged(&page(http, parsed.as_str()).await?),
    };
    if found.title.is_empty() {
        return Err(Error::Unsupported(format!("{url}: no song there")));
    }
    Ok(found)
}

/// Fetches a cover that [`details`] found; None when there is none to show.
pub(crate) async fn cover(http: &Http, details: &SongDetails) -> Option<Vec<u8>> {
    let url = details.cover_url.as_deref()?;
    // Only over TLS, and by name: a page cannot point this at the network
    // the device is on.
    let parsed = Url::parse(url).ok()?;
    if parsed.scheme() != "https" || parsed.domain().is_none() {
        return None;
    }
    let response = http.get_media(url, &[], None).await.ok()?;
    let mut body = std::pin::pin!(response.bytes_stream());
    let mut bytes = Vec::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.ok()?;
        if bytes.len() + chunk.len() > MAX_COVER {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    (!bytes.is_empty()).then_some(bytes)
}

fn oembed(endpoint: &str, link: &Url) -> String {
    let mut url: Url = endpoint.parse().expect("a constant");
    url.query_pairs_mut()
        .append_pair("format", "json")
        .append_pair("url", link.as_str());
    url.into()
}

async fn page(http: &Http, url: &str) -> Result<String> {
    let page = http.get_page(url, NAVIGATE).await?;
    if page.status != 200 {
        return Err(Error::Status {
            url: url.to_owned(),
            status: page.status,
        });
    }
    Ok(page.body)
}

async fn json(http: &Http, url: &str) -> Result<Value> {
    Ok(serde_json::from_str(&page(http, url).await?)?)
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().trim().to_owned()
}

fn some(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

/// An oEmbed answer's title, author and thumbnail.
fn named(value: &Value) -> SongDetails {
    SongDetails {
        title: text(value, "title"),
        artist: text(value, "author_name"),
        duration: 0.0,
        cover_url: some(text(value, "thumbnail_url")),
    }
}

fn youtube(value: &Value) -> SongDetails {
    let found = named(value);
    SongDetails {
        // An artist's automatic channel is "Name - Topic".
        artist: found.artist.trim_end_matches(" - Topic").to_owned(),
        ..found
    }
}

/// SoundCloud's title is "Title by Artist".
fn soundcloud(value: &Value) -> SongDetails {
    let found = named(value);
    let by = format!(" by {}", found.artist);
    SongDetails {
        title: found
            .title
            .strip_suffix(&by)
            .unwrap_or(&found.title)
            .to_owned(),
        ..found
    }
}

/// The embed page of a track, an album or a playlist.
fn spotify_embed(url: &Url) -> Option<String> {
    // The path may start with a language: /intl-de/track/<id>.
    let parts: Vec<&str> = url
        .path_segments()?
        .filter(|part| !part.starts_with("intl-"))
        .collect();
    match parts.as_slice() {
        [kind @ ("track" | "album" | "playlist" | "episode"), id, ..]
            if id.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            Some(format!("https://open.spotify.com/embed/{kind}/{id}"))
        }
        _ => None,
    }
}

fn spotify(html: &str, found: &mut SongDetails) {
    let Some(data) = scan::script_by_id(html, "__NEXT_DATA__")
        .and_then(|script| serde_json::from_str::<Value>(script).ok())
    else {
        return;
    };
    let entity = &data["props"]["pageProps"]["state"]["data"]["entity"];
    let artists: Vec<&str> = entity["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|artist| artist["name"].as_str())
        .collect();
    found.artist = if artists.is_empty() {
        text(entity, "subtitle")
    } else {
        artists.join(", ")
    };
    found.duration = entity["duration"].as_f64().unwrap_or_default() / 1000.0;
}

/// A song's id (`?i=`), else the album's, the path's last part.
fn apple_id(url: &Url) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == "i")
        .map(|(_, id)| id.into_owned())
        .or_else(|| url.path_segments()?.next_back().map(str::to_owned))
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
}

fn apple(value: &Value) -> SongDetails {
    let song = &value["results"][0];
    SongDetails {
        title: some(text(song, "trackName")).unwrap_or_else(|| text(song, "collectionName")),
        artist: text(song, "artistName"),
        duration: song["trackTimeMillis"].as_f64().unwrap_or_default() / 1000.0,
        cover_url: some(text(song, "artworkUrl100").replace("100x100", "300x300")),
    }
}

/// A track's id in `/track/<id>` or `/en/track/<id>`.
fn deezer_track(url: &Url) -> Option<String> {
    let parts: Vec<&str> = url.path_segments()?.collect();
    let at = parts.iter().position(|part| *part == "track")?;
    parts
        .get(at + 1)
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
        .map(|id| (*id).to_owned())
}

fn deezer(value: &Value) -> SongDetails {
    SongDetails {
        title: text(value, "title"),
        artist: text(&value["artist"], "name"),
        duration: value["duration"].as_f64().unwrap_or_default(),
        cover_url: some(text(&value["album"], "cover_medium")),
    }
}

/// A page's `<meta property="og:…" content="…">`, in either order.
fn meta(html: &str, name: &str) -> Option<String> {
    let mut rest = html;
    while let Some(at) = rest.find("<meta") {
        rest = &rest[at + 5..];
        let tag = &rest[..rest.find('>')?];
        let is = attribute(tag, "property").or_else(|| attribute(tag, "name"));
        if is.as_deref() == Some(name) {
            return attribute(tag, "content");
        }
    }
    None
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        // A whole attribute name, not another's end.
        let starts = rest[..at].ends_with(|c: char| c.is_whitespace());
        rest = &rest[at + name.len()..];
        let Some(value) = rest.strip_prefix('=').filter(|_| starts) else {
            continue;
        };
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let value = &value[1..];
        return Some(unescape(&value[..value.find(quote)?]));
    }
    None
}

fn unescape(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The Open Graph tags; Bandcamp's title is "Title, by Artist".
fn tagged(html: &str) -> SongDetails {
    let title = meta(html, "og:title").unwrap_or_default();
    let (title, artist) = match title.rsplit_once(", by ") {
        Some((title, artist)) => (title.to_owned(), artist.to_owned()),
        None => (title, String::new()),
    };
    SongDetails {
        title: title.trim().to_owned(),
        artist: some(artist)
            .or_else(|| meta(html, "twitter:audio:artist_name"))
            .unwrap_or_default(),
        duration: 0.0,
        cover_url: meta(html, "og:image").filter(|url| url.starts_with("https://")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn only_music_sites_are_asked() {
        for (link, expected) in [
            ("https://youtu.be/x", Some(Service::YouTube)),
            (
                "https://music.youtube.com/watch?v=x",
                Some(Service::YouTube),
            ),
            ("https://open.spotify.com/track/x", Some(Service::Spotify)),
            ("https://on.soundcloud.com/x", Some(Service::SoundCloud)),
            (
                "https://music.apple.com/us/album/a/1?i=2",
                Some(Service::Apple),
            ),
            ("https://link.deezer.com/s/x", Some(Service::Deezer)),
            ("https://someone.bandcamp.com/track/x", Some(Service::Page)),
            ("https://notyoutube.com/x", None),
            ("https://youtube.com.example.org/x", None),
            ("http://192.168.1.1/", None),
        ] {
            assert_eq!(service(&url(link)), expected, "{link}");
        }
    }

    #[test]
    fn the_link_goes_whole_into_oembeds_query() {
        assert_eq!(
            oembed("https://soundcloud.com/oembed", &url("https://soundcloud.com/a/b?x=1&y=2")),
            "https://soundcloud.com/oembed?format=json&url=https%3A%2F%2Fsoundcloud.com%2Fa%2Fb%3Fx%3D1%26y%3D2"
        );
    }

    #[test]
    fn reads_youtube_and_soundcloud() {
        let found = youtube(&json!({
            "title": "Song", "author_name": "Singer - Topic", "thumbnail_url": "https://i.ytimg.com/x.jpg"
        }));
        assert_eq!(
            (found.title.as_str(), found.artist.as_str()),
            ("Song", "Singer")
        );
        assert_eq!(
            found.cover_url.as_deref(),
            Some("https://i.ytimg.com/x.jpg")
        );
        let found =
            soundcloud(&json!({ "title": "Day by Day by Singer", "author_name": "Singer" }));
        assert_eq!(
            (found.title.as_str(), found.artist.as_str()),
            ("Day by Day", "Singer")
        );
    }

    #[test]
    fn reads_spotifys_embed_page() {
        assert_eq!(
            spotify_embed(&url("https://open.spotify.com/intl-de/track/4cOd?si=1")).as_deref(),
            Some("https://open.spotify.com/embed/track/4cOd")
        );
        assert_eq!(
            spotify_embed(&url("https://open.spotify.com/artist/4cOd")),
            None
        );
        let data = json!({ "props": { "pageProps": { "state": { "data": { "entity": {
            "artists": [{ "name": "One" }, { "name": "Two" }], "duration": 213560
        } } } } } });
        let html =
            format!("<script id=\"__NEXT_DATA__\" type=\"application/json\">{data}</script>");
        let mut found = named(&json!({ "title": "Song" }));
        spotify(&html, &mut found);
        assert_eq!(
            (found.artist.as_str(), found.duration),
            ("One, Two", 213.56)
        );
    }

    #[test]
    fn reads_apple_music_and_deezer() {
        assert_eq!(
            apple_id(&url("https://music.apple.com/us/album/a/15?i=16")).as_deref(),
            Some("16")
        );
        assert_eq!(
            apple_id(&url("https://music.apple.com/us/album/a/15")).as_deref(),
            Some("15")
        );
        assert_eq!(
            apple_id(&url("https://music.apple.com/us/playlist/a/pl.u-1")),
            None
        );
        let found = apple(&json!({ "results": [{
            "trackName": "Song", "artistName": "Singer", "trackTimeMillis": 1500,
            "artworkUrl100": "https://is1-ssl.mzstatic.com/a/100x100bb.jpg"
        }] }));
        assert_eq!(
            found,
            SongDetails {
                title: "Song".into(),
                artist: "Singer".into(),
                duration: 1.5,
                cover_url: Some("https://is1-ssl.mzstatic.com/a/300x300bb.jpg".into()),
            }
        );
        assert_eq!(
            deezer_track(&url("https://www.deezer.com/en/track/3135556")).as_deref(),
            Some("3135556")
        );
        assert_eq!(deezer_track(&url("https://www.deezer.com/album/1")), None);
        let found = deezer(&json!({
            "title": "Song", "duration": 226, "artist": { "name": "Singer" }, "album": { "cover_medium": "https://c/x.jpg" }
        }));
        assert_eq!((found.artist.as_str(), found.duration), ("Singer", 226.0));
    }

    #[test]
    fn reads_a_pages_tags() {
        let html = r#"<meta charset="utf-8"><meta content="Rock &amp; Roll, by Singer" property="og:title">
            <meta property="og:image" content="https://f4.bcbits.com/img/a1_5.jpg">"#;
        let found = tagged(html);
        assert_eq!(
            (found.title.as_str(), found.artist.as_str()),
            ("Rock & Roll", "Singer")
        );
        assert_eq!(
            found.cover_url.as_deref(),
            Some("https://f4.bcbits.com/img/a1_5.jpg")
        );
        assert_eq!(tagged("<meta property=og:title>").title, "");
    }
}
