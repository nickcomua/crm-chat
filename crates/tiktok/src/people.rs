//! Who people are: their names and pictures. The IM answers carry user ids
//! only; the messages page asks tiktok.com for the rest, in batches.

use crate::error::{Error, Result};
use crate::web::{query_string, Request, Web};
use serde::{Deserialize, Serialize};

/// The site whose page asks.
pub const SITE: &str = "https://www.tiktok.com";
/// The page asks for at most this many people at once.
pub const BATCH: usize = 99;

/// A person as the chat list shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub nickname: String,
    /// The `@name`, without the `@`.
    pub unique_id: String,
    /// The profile picture's address; "" when there is none.
    pub avatar: String,
    /// The largest picture TikTok gave, for showing it whole; "" when none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub large: String,
}

impl Person {
    /// The nickname, else the `@name`; `None` when TikTok gave neither.
    pub fn name(&self) -> Option<String> {
        if !self.nickname.is_empty() {
            Some(self.nickname.clone())
        } else if !self.unique_id.is_empty() {
            Some(format!("@{}", self.unique_id))
        } else {
            None
        }
    }
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    status_code: i64,
    #[serde(default)]
    users: Vec<User>,
}

#[derive(Deserialize)]
struct User {
    im_user_profile: Option<Profile>,
}

/// The id comes as a number or as text.
#[derive(Deserialize)]
#[serde(untagged)]
enum Id {
    Number(i64),
    Text(String),
}

#[derive(Deserialize)]
struct Profile {
    user_id: Id,
    #[serde(default)]
    unique_id: Option<String>,
    #[serde(default)]
    nick_name: Option<String>,
    #[serde(default)]
    avatars: Option<Avatars>,
}

#[derive(Deserialize)]
struct Avatars {
    avatar_small: Option<Image>,
    avatar_medium: Option<Image>,
    avatar_larger: Option<Image>,
}

#[derive(Clone, Deserialize)]
struct Image {
    #[serde(default)]
    url_list: Vec<String>,
}

impl Image {
    /// The page prefers an address that is not WebP.
    fn url(self) -> Option<String> {
        let at = self
            .url_list
            .iter()
            .position(|url| !url.contains(".webp"))
            .unwrap_or_default();
        self.url_list.into_iter().nth(at)
    }
}

fn read(answer: Answer) -> Result<Vec<(i64, Person)>> {
    if answer.status_code != 0 {
        return Err(Error::Refused {
            code: answer.status_code,
            message: "people's names".into(),
        });
    }
    Ok(answer
        .users
        .into_iter()
        .filter_map(|user| {
            let profile = user.im_user_profile?;
            let id = match profile.user_id {
                Id::Number(id) => id,
                Id::Text(text) => text.parse().ok()?,
            };
            let (small, large) = match profile.avatars {
                Some(a) => {
                    let large = a
                        .avatar_larger
                        .or(a.avatar_medium.clone())
                        .and_then(Image::url);
                    (
                        a.avatar_small.or(a.avatar_medium).and_then(Image::url),
                        large,
                    )
                }
                None => (None, None),
            };
            Some((
                id,
                Person {
                    nickname: profile.nick_name.unwrap_or_default(),
                    unique_id: profile.unique_id.unwrap_or_default(),
                    avatar: small.unwrap_or_default(),
                    large: large.unwrap_or_default(),
                },
            ))
        })
        .collect())
}

/// Looks up to [`BATCH`] people up on `site` ([`SITE`]).
pub async fn profiles(web: &Web, site: &str, ids: &[i64]) -> Result<Vec<(i64, Person)>> {
    let wanted: Vec<String> = ids.iter().take(BATCH).map(i64::to_string).collect();
    let query = query_string(&[
        ("aid", "1988".to_owned()),
        ("user_ids", serde_json::to_string(&wanted)?),
    ]);
    let url = format!("{site}/tiktok/v1/im/user/profile/");
    let mut request = Request::get(&url, query);
    request.accept = "*/*";
    request.referer = Some("https://www.tiktok.com/messages");
    let response = web.send(request).await?;
    if response.status != 200 {
        return Err(Error::Protocol(format!(
            "people's names answered HTTP {}",
            response.status
        )));
    }
    read(serde_json::from_slice(&response.body)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_people() {
        let answer = r#"{"status_code":0,"users":[
            {"im_user_profile":{"user_id":"2","unique_id":"bo","nick_name":"Bo","avatars":{
                "avatar_small":{"url_list":["https://cdn.test/a.webp","https://cdn.test/a.jpeg"]},
                "avatar_larger":{"url_list":["https://cdn.test/big.jpeg"]}}}},
            {"im_user_profile":{"user_id":3,"unique_id":"cy","nick_name":"","avatars":{}}},
            {}]}"#;
        let people = read(serde_json::from_str(answer).unwrap()).unwrap();
        assert_eq!(people.len(), 2);
        assert_eq!(
            (people[0].0, people[0].1.name()),
            (2, Some("Bo".to_owned()))
        );
        assert_eq!(people[0].1.avatar, "https://cdn.test/a.jpeg");
        assert_eq!(people[0].1.large, "https://cdn.test/big.jpeg");
        assert_eq!(people[1].1.large, "");
        assert_eq!(
            (people[1].0, people[1].1.name()),
            (3, Some("@cy".to_owned()))
        );
        assert!(read(serde_json::from_str(r#"{"status_code":400}"#).unwrap()).is_err());
    }
}
