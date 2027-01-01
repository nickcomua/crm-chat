//! The account itself: where it is logged in, its name and picture, and
//! those it blocked, as the settings of Discord's page have them.

use base64::Engine as _;
use crm_chat_core::{Device, DeviceList};
use http::Method;
use serde_json::{json, Value};
use twilight_model::user::User as WireUser;

use crate::client::Client;
use crate::error::Error;
use crate::model::{account_from_wire, sender_from_wire, Sender};
use crate::proto::gateway::WirePrivateChannel;
use crate::Result;

/// Discord's relationship type of someone blocked.
const BLOCKED: u8 = 2;
/// The most logins one call ends.
const MOST_ENDED: usize = 64;
/// The longest display name Discord takes.
pub const NAME_LENGTH: usize = 32;

/// The logins of an answer to `GET /auth/sessions`: this one (`own`, READY's
/// hash of it) first, then the last used. Which is this one has to be known
/// before any can be ended: ending it would log this app out.
fn devices(answer: &Value, own: Option<&str>) -> DeviceList {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let sessions = answer["user_sessions"].as_array();
    let mut devices: Vec<Device> = sessions
        .into_iter()
        .flatten()
        .filter_map(|session| {
            let id = session["id_hash"].as_str()?.to_owned();
            let info = &session["client_info"];
            let used = session["approx_last_used_time"].as_str();
            let used = used.and_then(|at| twilight_model::util::Timestamp::parse(at).ok());
            let current = own == Some(id.as_str());
            let system = text(&info["os"]);
            let app = text(&info["platform"]);
            let name = [&app, &system].into_iter().find(|name| !name.is_empty());
            Some(Device {
                name: name.map_or_else(|| "Unknown device".to_owned(), Clone::clone),
                app: String::new(),
                system,
                place: text(&info["location"]),
                active: used.map_or(0, |at| at.as_secs()),
                current,
                id,
                ..Device::default()
            })
        })
        .collect();
    let own_known = devices.iter().any(|device| device.current);
    for device in &mut devices {
        device.can_end = own_known && !device.current;
    }
    devices.sort_by_key(|device| (!device.current, -device.active));
    DeviceList {
        ends_others: own_known && devices.len() > 1,
        devices,
        idle_days: None,
        idle_choices: Vec::new(),
    }
}

/// A picture as Discord takes it in JSON.
pub(crate) fn data_url(bytes: &[u8]) -> Result<String> {
    let mime = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => {
            return Err(Error::Told(
                "Discord takes a PNG, JPEG, GIF or WebP picture".to_owned(),
            ))
        }
    };
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{mime};base64,{data}"))
}

impl Client {
    async fn own_session(&self) -> Option<String> {
        self.rest().session_snapshot().await?.auth_session_id_hash
    }

    /// Where the account is logged in (`GET /auth/sessions`).
    pub async fn logins(&self) -> Result<DeviceList> {
        let answer: Value = self
            .rest()
            .request_json(
                Method::GET,
                "GET /auth/sessions",
                "/auth/sessions",
                Option::<&()>::None,
                true,
            )
            .await?;
        Ok(devices(&answer, self.own_session().await.as_deref()))
    }

    /// Logs out the named logins (`POST /auth/sessions/logout`). Never this
    /// one, and none while it is not known which this one is.
    pub async fn end_logins(&self, logins: &[String]) -> Result<()> {
        let own = self.own_session().await;
        if own.is_none_or(|own| logins.contains(&own)) {
            return Err(Error::Told(
                "That would log this app out: nothing was done".to_owned(),
            ));
        }
        for some in logins.chunks(MOST_ENDED) {
            self.rest()
                .request_empty(
                    Method::POST,
                    "POST /auth/sessions/logout",
                    "/auth/sessions/logout",
                    Some(&json!({ "session_id_hashes": some })),
                    true,
                )
                .await?;
        }
        Ok(())
    }

    /// Changes fields of the account (`PATCH /users/@me`) that Discord asks
    /// no password for; the others stay.
    async fn change_self(&self, change: Value) -> Result<()> {
        let user: WireUser = self
            .rest()
            .request_json(
                Method::PATCH,
                "PATCH /users/@me",
                "/users/@me",
                Some(&change),
                true,
            )
            .await?;
        let mut state = self.state().write().await;
        state.know(sender_from_wire(&user));
        state.account = Some(account_from_wire(&user));
        drop(state);
        self.rest()
            .update_session(|session| session.display_name.clone_from(&user.global_name))
            .await;
        Ok(())
    }

    /// Names the account; without a name Discord shows the username.
    pub async fn set_display_name(&self, name: &str) -> Result<()> {
        let name = name.trim();
        if name.chars().count() > NAME_LENGTH {
            return Err(Error::Told(format!(
                "A name on Discord has at most {NAME_LENGTH} characters"
            )));
        }
        let name = (!name.is_empty()).then_some(name);
        self.change_self(json!({ "global_name": name })).await
    }

    /// Changes the account's picture, or takes it away.
    pub async fn set_picture(&self, picture: Option<&[u8]>) -> Result<()> {
        let picture = picture.map(data_url).transpose()?;
        self.change_self(json!({ "avatar": picture })).await
    }

    /// Changes a group DM's picture, or takes it away.
    pub async fn set_group_picture(&self, channel: &str, picture: Option<&[u8]>) -> Result<()> {
        let channel = crate::snowflake::parse_id(channel)?;
        let picture = picture.map(data_url).transpose()?;
        let group: WirePrivateChannel = self
            .rest()
            .request_json(
                Method::PATCH,
                &format!("PATCH /channels/{channel}"),
                &format!("/channels/{channel}"),
                Some(&json!({ "icon": picture })),
                true,
            )
            .await?;
        self.state().write().await.merge_private_channels(&[group]);
        Ok(())
    }

    /// Those the account blocked, by name.
    pub async fn blocked_people(&self) -> Vec<Sender> {
        let mut people = Vec::new();
        for (id, kind) in self.relationships().await {
            if kind != BLOCKED {
                continue;
            }
            people.push(self.known_user(&id).await.unwrap_or(Sender {
                name: "Someone on Discord".to_owned(),
                username: String::new(),
                avatar_url: None,
                id,
            }));
        }
        people.sort_by_key(|person| person.name.to_lowercase());
        people
    }
}

#[cfg(test)]
mod tests {
    use super::{data_url, devices};
    use serde_json::json;

    fn answer() -> serde_json::Value {
        json!({ "user_sessions": [
            { "id_hash": "old", "approx_last_used_time": "2026-12-01T10:00:00.000000+00:00",
              "client_info": { "os": "Android", "platform": "Discord Android", "location": "Lviv, Ukraine" } },
            { "id_hash": "new", "approx_last_used_time": "2026-12-22T10:00:00.000000+00:00",
              "client_info": { "os": "Windows", "platform": null, "location": null } },
            { "id_hash": "own", "approx_last_used_time": "2026-12-20T10:00:00.000000+00:00",
              "client_info": { "os": "Linux", "platform": "Chrome", "location": "Lviv, Ukraine" } }
        ]})
    }

    #[test]
    fn this_login_is_first_and_never_ended() {
        let list = devices(&answer(), Some("own"));
        let told: Vec<_> = list
            .devices
            .iter()
            .map(|one| (one.id.as_str(), one.name.as_str(), one.can_end))
            .collect();
        assert_eq!(
            told,
            [
                ("own", "Chrome", false),
                ("new", "Windows", true),
                ("old", "Discord Android", true)
            ]
        );
        assert!(list.devices[0].current && list.ends_others);
        assert_eq!(list.devices[2].place, "Lviv, Ukraine");
        assert_eq!(list.idle_days, None);
    }

    #[test]
    fn none_is_ended_while_this_one_is_not_known() {
        for own in [None, Some("other")] {
            let list = devices(&answer(), own);
            assert!(!list.ends_others);
            assert!(list.devices.iter().all(|one| !one.can_end && !one.current));
        }
        assert!(devices(&json!({}), Some("own")).devices.is_empty());
    }

    #[test]
    fn a_picture_says_its_kind() {
        let png = data_url(b"\x89PNG\r\n").expect("a picture");
        assert_eq!(png, "data:image/png;base64,iVBORw0K");
        assert!(data_url(b"%PDF-1.7").is_err());
    }
}
