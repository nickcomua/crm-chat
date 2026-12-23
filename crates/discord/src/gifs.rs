//! Discord's GIF panel: its search, what is in fashion, and the favourites
//! kept with the account.
//!
//! A GIF is sent as its address and nothing else; Discord makes the moving
//! picture of it (`embeds::gif`). The favourites are field 2
//! (`FavoriteGIFs`) of the account's settings of kind 2 (`settings.rs`,
//! `FrecencyUserSettings`); what is not known in it goes back as it was.

use http::Method;
use serde::Deserialize;
use serde_json::Value;

use crate::client::Client;
use crate::rest::{utf8_encoded, RestClient};
use crate::settings::{field, fields, number_of, put, text_of, unread, Held};

/// At most this many for a query.
const PAGE: usize = 50;
/// The settings the favourites are in, and their field.
const KIND: u8 = 2;
const FAVOURITES: u64 = 2;

/// A GIF of the panel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Gif {
    #[serde(default)]
    pub id: String,
    /// What is sent.
    pub url: String,
    /// The moving picture itself.
    pub src: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

fn https(url: &str) -> String {
    match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_owned(),
    }
}

/// The GIFs of an answer. What pays to be in the list is not one of them.
pub fn found(answer: &[Value]) -> Vec<Gif> {
    let paid = |gif: &Value| {
        ["ad", "is_ad", "sponsored", "promoted"]
            .iter()
            .any(|mark| !matches!(gif[*mark], Value::Null | Value::Bool(false)))
            || gif["type"] == "ad"
    };
    answer
        .iter()
        .filter(|gif| !paid(gif))
        .filter_map(|gif| Gif::deserialize(gif).ok())
        .map(|gif| Gif {
            src: https(&gif.src),
            ..gif
        })
        .filter(|gif| gif.src.starts_with("https://") && gif.url.starts_with("https://"))
        .collect()
}

/// A favourite, and its place: the highest is the newest.
fn favourite(entry: &[u8]) -> Option<(u32, Gif)> {
    let mut gif = Gif {
        id: String::new(),
        url: String::new(),
        src: String::new(),
        width: 0,
        height: 0,
    };
    let mut order = 0;
    for (number, held) in fields(entry)? {
        match (number, held) {
            (1, key) => gif.url = text_of(&key)?,
            (2, Held::Bytes(value)) => {
                for (number, held) in fields(value)? {
                    match number {
                        2 => gif.src = https(&text_of(&held)?),
                        3 => gif.width = number_of(&held),
                        4 => gif.height = number_of(&held),
                        5 => order = number_of(&held),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    (!gif.url.is_empty() && !gif.src.is_empty()).then_some((order, gif))
}

/// The favourites, newest first.
fn favourites(settings: &[u8]) -> Option<Vec<Gif>> {
    let mut found: Vec<(u32, Gif)> = fields(field(settings, FAVOURITES)?)?
        .into_iter()
        .filter_map(|(number, held)| match held {
            Held::Bytes(entry) if number == 1 => favourite(entry),
            _ => None,
        })
        .collect();
    found.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
    Some(found.into_iter().map(|(_, gif)| gif).collect())
}

/// The settings to send so that `url` is a favourite (`gif`), or none.
fn changed(settings: &[u8], url: &str, gif: Option<&Gif>) -> Option<Vec<u8>> {
    let mut list = Vec::new();
    let mut last = 0;
    for (number, held) in fields(field(settings, FAVOURITES)?)? {
        if let (1, Held::Bytes(entry)) = (number, &held) {
            if let Some((order, known)) = favourite(entry) {
                last = last.max(order);
                if known.url == url {
                    continue;
                }
            }
        }
        put(&mut list, number, &held);
    }
    if let Some(gif) = gif {
        let mut value = Vec::new();
        // GIFType: 1 a picture, 2 a video.
        let path = gif.src.split('?').next().unwrap_or_default();
        let video = path.ends_with(".mp4") || path.ends_with(".webm");
        put(&mut value, 1, &Held::Number(if video { 2 } else { 1 }));
        put(&mut value, 2, &Held::Bytes(gif.src.as_bytes()));
        put(&mut value, 3, &Held::Number(gif.width.into()));
        put(&mut value, 4, &Held::Number(gif.height.into()));
        put(&mut value, 5, &Held::Number(u64::from(last) + 1));
        let mut entry = Vec::new();
        put(&mut entry, 1, &Held::Bytes(url.as_bytes()));
        put(&mut entry, 2, &Held::Bytes(&value));
        put(&mut list, 1, &Held::Bytes(&entry));
    }
    let mut out = Vec::new();
    put(&mut out, FAVOURITES, &Held::Bytes(&list));
    Some(out)
}

impl RestClient {
    async fn gifs(&self, query: &str) -> crate::Result<Vec<Gif>> {
        let (label, path) = if query.is_empty() {
            (
                "GET /gifs/trending-gifs",
                format!("/gifs/trending-gifs?media_format=mp4&locale=en-US&limit={PAGE}"),
            )
        } else {
            let query = utf8_encoded(query);
            (
                "GET /gifs/search",
                format!("/gifs/search?q={query}&media_format=mp4&locale=en-US&limit={PAGE}"),
            )
        };
        let answer: Vec<Value> = self
            .request_json(Method::GET, label, &path, Option::<&()>::None, true)
            .await?;
        Ok(found(&answer))
    }
}

impl Client {
    /// GIFs for a query, or those in fashion.
    pub async fn find_gifs(&self, query: &str) -> crate::Result<Vec<Gif>> {
        self.rest().gifs(query.trim()).await
    }

    pub async fn favourite_gifs(&self) -> crate::Result<Vec<Gif>> {
        favourites(&self.rest().settings(KIND).await?).ok_or_else(unread)
    }

    /// Makes `url` a favourite, or takes it off the list. The list is read
    /// first: the change sends it whole.
    pub async fn change_favourite(&self, url: &str, gif: Option<&Gif>) -> crate::Result<()> {
        let kept = self.rest().settings(KIND).await?;
        let settings = changed(&kept, url, gif).ok_or_else(unread)?;
        self.rest().change_settings(KIND, &settings).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn gif(url: &str) -> Gif {
        Gif {
            id: String::new(),
            url: url.into(),
            src: format!("https://media.example/{}.mp4", url.len()),
            width: 300,
            height: 200,
        }
    }

    #[test]
    fn a_search_gives_gifs_and_no_ads() {
        let answer = json!([
            {"id": "1", "url": "https://gif.example/view/1", "src": "//media.example/1.mp4",
             "gif_src": "//media.example/1.gif", "width": 10, "height": 20},
            {"id": "2", "url": "https://shop.example/", "src": "//media.example/2.mp4", "ad": {"by": "Shop"}},
            {"id": "3", "url": "https://shop.example/", "src": "//media.example/3.mp4", "type": "ad"},
            {"id": "4", "url": "javascript:x", "src": "//media.example/4.mp4"},
            {"id": "5"}
        ]);
        let found = found(answer.as_array().expect("a list"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].src, "https://media.example/1.mp4");
        assert_eq!((found[0].width, found[0].height), (10, 20));
    }

    #[test]
    fn favourites_are_added_and_taken_off_and_the_rest_stays() {
        // Another setting (6), and in the favourites a flag (2) and a field
        // nobody here knows (9).
        let mut list = Vec::new();
        put(&mut list, 2, &Held::Number(1));
        put(&mut list, 9, &Held::Bytes(b"later"));
        let mut settings = Vec::new();
        put(&mut settings, 6, &Held::Bytes(b"emoji"));
        put(&mut settings, 2, &Held::Bytes(&list));
        assert_eq!(favourites(&settings), Some(Vec::new()));

        let (one, two) = (gif("https://a.example/1"), gif("https://a.example/22"));
        let settings = changed(&settings, &one.url, Some(&one)).expect("changed");
        let settings = changed(&settings, &two.url, Some(&two)).expect("changed");
        assert_eq!(favourites(&settings), Some(vec![two.clone(), one.clone()]));
        // Only the favourites are sent.
        assert_eq!(fields(&settings).expect("fields").len(), 1);
        let kept = fields(field(&settings, FAVOURITES).expect("a field")).expect("fields");
        assert!(kept.contains(&(2, Held::Number(1))));
        assert!(kept.contains(&(9, Held::Bytes(b"later"))));

        // Once more is not twice; it comes first again.
        let settings = changed(&settings, &one.url, Some(&one)).expect("changed");
        assert_eq!(favourites(&settings), Some(vec![one.clone(), two.clone()]));
        let settings = changed(&settings, &one.url, None).expect("changed");
        assert_eq!(favourites(&settings), Some(vec![two]));
    }

    #[test]
    fn broken_settings_are_not_written_over() {
        assert_eq!(changed(&[0x12, 0x7f, 1], "https://a.example/", None), None);
        assert_eq!(favourites(&[0x0b]), None);
    }
}
