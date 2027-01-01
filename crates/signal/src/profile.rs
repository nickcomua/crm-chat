//! The account's own profile: its name, "about" and picture.
//!
//! It goes out whole, locked with the profile's key, so what is not changed
//! is sent as it was: also what this app does not show, whether the number
//! is to be seen and the address for payments. The service library leaves
//! those two out and cannot send a picture, so the request is made here.

use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit};
use base64::Engine;
use crm_chat_core::{DetailChange, DetailKey, Device, DeviceList, Named, OwnDetails, PhotoPage};
use crm_chat_network::{Error, Result};
use http::Method;
use presage::libsignal_service::configuration::Endpoint;
use presage::libsignal_service::prelude::ProfileKey;
use presage::libsignal_service::profile_cipher::ProfileCipher;
use presage::libsignal_service::profile_name::ProfileName;
use presage::libsignal_service::proto::{sync_message, SyncMessage};
use presage::libsignal_service::protocol::Aci;
use presage::libsignal_service::push_service::{
    AttachmentV2UploadAttributes, HttpAuthOverride, PushService,
};
use presage::libsignal_service::websocket::account::DeviceCapabilities;
use presage::libsignal_service::websocket::profile::SignalServiceProfile;
use presage::libsignal_service::zkgroup;
use presage::store::{ContentsStore, StateStore};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::client::{say, Worker, PROFILE_WAIT};
use crate::convert::BASE64;
use crate::groups::not_read;
use crate::own_username;
use crate::phone;
use crate::vault;
use crate::wire;

/// Signal's apps take a first and a last name of this many bytes.
const NAME: usize = 128;
/// The account's record: the names and the picture's path.
const ACCOUNT: u32 = 4;
const GIVEN: u32 = 2;
const FAMILY: u32 = 3;
const PICTURE: u32 = 4;

/// The profile as Signal keeps it: every value locked, in base64.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    name: Option<String>,
    about: Option<String>,
    about_emoji: Option<String>,
    payment_address: Option<String>,
    phone_number_sharing: Option<String>,
    avatar: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Write {
    version: String,
    commitment: String,
    name: String,
    about: String,
    about_emoji: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    phone_number_sharing: Option<String>,
    avatar: bool,
    same_avatar: bool,
}

/// What changes in the profile.
pub enum Change {
    Name(ProfileName<String>),
    About(Option<String>, Option<String>),
    Picture(Option<Vec<u8>>),
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::new(format!("Signal did not take the profile: {error}"))
}

fn version(key: &ProfileKey, me: Aci) -> Result<String> {
    let version = zkgroup::serialize(&key.get_profile_key_version(me));
    String::from_utf8(version).map_err(failed)
}

/// The profile to send, from the one that is there.
fn write(key: &ProfileKey, me: Aci, kept: Kept, change: &Change) -> Result<Write> {
    let cipher = ProfileCipher::new(*key);
    let rng = &mut rand::rng();
    let mut write = Write {
        version: version(key, me)?,
        commitment: BASE64.encode(zkgroup::serialize(&key.get_commitment(me))),
        name: kept.name.unwrap_or_default(),
        about: kept.about.unwrap_or_default(),
        about_emoji: kept.about_emoji.unwrap_or_default(),
        payment_address: kept.payment_address,
        phone_number_sharing: kept.phone_number_sharing,
        avatar: kept.avatar.is_some_and(|path| !path.is_empty()),
        same_avatar: true,
    };
    match change {
        Change::Name(name) => {
            let name = cipher.encrypt_name(name.as_ref(), rng).map_err(failed)?;
            write.name = BASE64.encode(name);
        }
        Change::About(text, emoji) => {
            let text = text.clone().unwrap_or_default();
            let emoji = emoji.clone().unwrap_or_default();
            write.about = BASE64.encode(cipher.encrypt_about(text, rng).map_err(failed)?);
            write.about_emoji = BASE64.encode(cipher.encrypt_emoji(emoji, rng).map_err(failed)?);
        }
        Change::Picture(picture) => {
            write.avatar = picture.is_some();
            write.same_avatar = false;
        }
    }
    if write.name.is_empty() {
        return Err(failed("the account has no name yet"));
    }
    Ok(write)
}

/// A picture locked with the profile's key: a nonce, then the rest.
fn lock(key: &ProfileKey, picture: &[u8]) -> Result<Vec<u8>> {
    let mut nonce = [0; 12];
    rand::rng().fill_bytes(&mut nonce);
    let locked = Aes256Gcm::new(&key.get_bytes().into()).encrypt(&nonce.into(), picture);
    let locked = locked.map_err(|_| failed("the picture could not be locked"))?;
    Ok([nonce.as_slice(), &locked].concat())
}

/// A name as Signal's apps take it: a first name, and maybe a last one.
fn named(first: &str, last: &str) -> Result<ProfileName<String>> {
    let (first, last) = (first.trim(), last.trim());
    if first.is_empty() {
        return Err(Error::new("Signal needs a first name"));
    }
    if first.len() > NAME || last.len() > NAME {
        return Err(Error::new("The name is too long for Signal"));
    }
    Ok(ProfileName {
        given_name: first.to_owned(),
        family_name: (!last.is_empty()).then(|| last.to_owned()),
    })
}

async fn ask(
    service: &PushService,
    method: Method,
    path: &str,
    body: Option<Vec<u8>>,
) -> Result<Vec<u8>> {
    if !vault::reads(&method, path) {
        vault::may_write()?;
    }
    let asked = service.request(
        method,
        Endpoint::service(path),
        HttpAuthOverride::NoOverride,
    );
    let mut asked = asked.map_err(failed)?;
    if let Some(body) = body {
        asked = asked.header("Content-Type", "application/json").body(body);
    }
    let answer = asked.send().await.map_err(failed)?;
    let answer = answer.error_for_status().map_err(failed)?;
    Ok(answer.bytes().await.map_err(failed)?.to_vec())
}

/// What this device can do, as presage would tell it with the settings of the
/// whole account.
fn abilities() -> DeviceCapabilities {
    DeviceCapabilities {
        storage: true,
        transfer: false,
        attachment_backfill: false,
        spqr: true,
        profiles_v2: false,
        username_change_sync_message: true,
    }
}

/// The name of a profile without one.
fn nameless() -> ProfileName<String> {
    ProfileName {
        given_name: String::new(),
        family_name: None,
    }
}

impl Worker {
    /// Tells Signal what this device can do, and nothing about the account.
    pub(crate) async fn tell_abilities(&self) -> std::convert::Infallible {
        let told = async {
            let body = serde_json::to_vec(&abilities()).map_err(failed)?;
            let service = self.service().await?;
            let path = "/v1/devices/capabilities";
            ask(&service, Method::PUT, path, Some(body)).await
        };
        if told.await.is_err() {
            tracing::warn!("Signal was not told what this device can do");
        }
        std::future::pending().await
    }

    /// Whether each of the account's devices knows the word that the username
    /// changed.
    pub(crate) async fn all_hear_usernames(&self) -> Result<bool> {
        let me = Aci::from(self.me);
        let version = version(&self.own_key().await?, me)?;
        let path = format!("/v1/profile/{}/{version}", me.service_id_string());
        let service = self.service().await?;
        let profile = ask(&service, Method::GET, &path, None).await?;
        let profile: SignalServiceProfile = serde_json::from_slice(&profile).map_err(failed)?;
        Ok(profile.capabilities.username_change_sync_message)
    }

    pub(crate) async fn change_profile(&self, change: Change) -> Result<()> {
        let me = Aci::from(self.me);
        vault::may_write()?;
        // Signal still gives the profile for an old key. Written with it, that
        // one would be the current one again, against the phone.
        self.own_credential().await?;
        let key = self.own_key().await?;
        let mut service = self.service().await?;
        let path = format!(
            "/v1/profile/{}/{}",
            me.service_id_string(),
            version(&key, me)?
        );
        let kept = ask(&service, Method::GET, &path, None).await?;
        let kept: Kept = serde_json::from_slice(&kept).map_err(failed)?;
        if kept.name.as_deref().is_none_or(str::is_empty) {
            return Err(failed("the present one could not be read. Try again later"));
        }
        let picture = match &change {
            Change::Picture(Some(picture)) => Some(lock(&key, picture)?),
            _ => None,
        };
        let write = write(&key, me, kept, &change)?;
        let write = serde_json::to_vec(&write).map_err(failed)?;
        let answer = ask(&service, Method::PUT, "/v1/profile", Some(write)).await?;
        if let Some(picture) = picture {
            let form: AttachmentV2UploadAttributes =
                serde_json::from_slice(&answer).map_err(failed)?;
            let picture = std::io::Cursor::new(picture);
            let sent = service
                .upload_to_cdn0("", form, "file".to_owned(), picture)
                .await;
            sent.map_err(failed)?;
        }

        // How it is now, for this device, and for the others.
        let now = ask(&service, Method::GET, &path, None).await?;
        let now: SignalServiceProfile = serde_json::from_slice(&now).map_err(failed)?;
        let now = ProfileCipher::new(key).decrypt(now).map_err(failed)?;
        let mut store = self.store.clone();
        let saved = store.save_profile(self.me, key, now.clone(), chrono::Utc::now());
        saved.await.map_err(|error| Error::new(error.to_string()))?;
        self.own_picture(now.avatar.as_deref())?;
        let latest = sync_message::fetch_latest::Type::LocalProfile;
        self.sync(SyncMessage {
            content: Some(sync_message::Content::FetchLatest(
                sync_message::FetchLatest {
                    r#type: Some(latest.into()),
                },
            )),
            ..SyncMessage::with_padding(&mut rand::rng())
        })
        .await?;

        // The devices share the name and the picture as well.
        let name = now.name.unwrap_or_else(nameless);
        let shared = [
            (GIVEN, name.given_name),
            (FAMILY, name.family_name.unwrap_or_default()),
            (PICTURE, now.avatar.unwrap_or_default()),
        ];
        let rewritten = self
            .rewrite(phone::ACCOUNT, &|record| {
                let unreadable = || Error::new("What your phone shares cannot be read");
                let values = wire::values(record, ACCOUNT).ok_or_else(unreadable)?;
                let mut account = values.first().ok_or_else(unreadable)?.to_vec();
                for (number, value) in &shared {
                    account = wire::set_value(&account, *number, value.as_bytes())
                        .ok_or_else(unreadable)?;
                }
                wire::set_value(record, ACCOUNT, &account).ok_or_else(unreadable)
            })
            .await;
        if let Err(error) = rewritten {
            // The phone was told above, and shares it itself.
            tracing::info!("the profile was not written to what is shared: {error}");
        }
        Ok(())
    }

    /// The picture in the chat with oneself.
    pub(crate) fn own_picture(&self, path: Option<&str>) -> Result<()> {
        let me = self.hub.me().to_owned();
        if self.hub.find_chat(&me)?.is_none() {
            return Ok(());
        }
        let file = match path.filter(|path| !path.is_empty()) {
            Some(path) => {
                let source = json!({ "avatar": me });
                Some(
                    self.hub
                        .file(&format!("avatar/{path}"), "avatar.jpg", &source)?,
                )
            }
            None => None,
        };
        self.hub.chat(&me, |chat| chat.photo = file)
    }

    pub(crate) async fn change_picture(&self, picture: Option<Vec<u8>>) -> Result<PhotoPage> {
        self.change_profile(Change::Picture(picture)).await?;
        let me = self.hub.me().to_owned();
        self.pictures(&me)
    }

    pub(crate) async fn own_details(&self) -> Result<OwnDetails> {
        self.look_at(self.me, PROFILE_WAIT).await;
        let mut manager = self.manager().await.map_err(|error| say(&error))?;
        let own = Box::pin(manager.retrieve_profile()).await;
        let name = own.map_err(|error| say(&error))?.name;
        let name = name.unwrap_or_else(nameless);
        let data = self.store.load_registration_data().await;
        let data = data.ok().flatten().ok_or_else(not_read)?;
        let (username, link) = own_username::username(&self.hub);
        Ok(OwnDetails {
            name: name.given_name,
            last_name: name.family_name.unwrap_or_default(),
            username,
            link,
            number: data.phone_number.to_string(),
            can: vec![DetailKey::Name, DetailKey::LastName, DetailKey::Username],
            note: "A Signal username ends in a dot and digits, like ada.42. Leave them out, and Signal picks some".to_owned(),
            ..OwnDetails::default()
        })
    }

    pub(crate) async fn change_details(&self, change: DetailChange) -> Result<OwnDetails> {
        match change {
            DetailChange::Name { name, last_name } => {
                let name = Change::Name(named(&name, &last_name)?);
                self.change_profile(name).await?;
            }
            DetailChange::Username { username } => self.change_username(&username).await?,
            _ => return Err(Error::new("Signal has that on your phone only")),
        }
        self.own_details().await
    }

    /// The account's devices. Only the phone may take one off.
    pub(crate) async fn devices(&self) -> Result<DeviceList> {
        let manager = self.manager().await.map_err(|error| say(&error))?;
        let devices = Box::pin(manager.devices()).await;
        let devices = devices.map_err(|error| say(&error))?;
        let data = self.store.load_registration_data().await;
        let mine = data.ok().flatten().and_then(|data| data.device_id);
        let devices = devices.into_iter().map(|device| {
            let id = u32::from(device.id);
            let phone = id == 1;
            Device {
                id: id.to_string(),
                name: match device.name {
                    Some(name) if !name.is_empty() => name,
                    _ if phone => "Your phone".to_owned(),
                    _ => "A linked device".to_owned(),
                },
                since: device.created_at.timestamp(),
                active: device.last_seen.timestamp(),
                current: mine == Some(id),
                ..Device::default()
            }
        });
        Ok(DeviceList {
            devices: devices.collect(),
            ..DeviceList::default()
        })
    }

    pub(crate) fn blocked(&self) -> Result<Vec<Named>> {
        let mut blocked = Vec::new();
        for row in self.hub.chats()? {
            let shared = phone::shared(&self.hub, &row.id);
            if !row.group && shared.is_some_and(|shared| shared.blocked) {
                blocked.push(Named {
                    user: row.id,
                    name: row.title,
                });
            }
        }
        Ok(blocked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::prelude::Uuid;

    #[test]
    fn what_is_not_changed_goes_out_as_it_was() {
        let key = ProfileKey::create([5; 32]);
        let me = Aci::from(Uuid::from_u128(1));
        let kept = Kept {
            name: Some("name".into()),
            about: Some("about".into()),
            about_emoji: Some("emoji".into()),
            payment_address: Some("pay".into()),
            phone_number_sharing: Some("number".into()),
            avatar: Some("profiles/x".into()),
        };
        let name = named(" Ada ", "Example").expect("a name");
        let sent = write(&key, me, kept.clone(), &Change::Name(name)).expect("written");
        assert_eq!((&*sent.about, &*sent.about_emoji), ("about", "emoji"));
        assert_eq!(sent.payment_address.as_deref(), Some("pay"));
        assert_eq!(sent.phone_number_sharing.as_deref(), Some("number"));
        assert_eq!((sent.avatar, sent.same_avatar), (true, true));
        let cipher = ProfileCipher::new(key);
        let name = cipher.decrypt_name(BASE64.decode(&sent.name).expect("base64"));
        let name = name.expect("opened").expect("a name");
        assert_eq!(
            (&*name.given_name, name.family_name.as_deref()),
            ("Ada", Some("Example"))
        );

        let none = write(&key, me, kept.clone(), &Change::Picture(None)).expect("written");
        assert_eq!((none.avatar, none.same_avatar), (false, false));
        let some = write(&key, me, kept, &Change::Picture(Some(vec![1]))).expect("written");
        assert_eq!(
            (some.avatar, some.same_avatar, &*some.name),
            (true, false, "name")
        );
        // Nothing without a name.
        assert!(write(&key, me, Kept::default(), &Change::Picture(None)).is_err());
        assert!(named(" ", "x").is_err() && named(&"x".repeat(129), "").is_err());
    }

    #[test]
    fn a_picture_opens_with_the_profiles_key() {
        let key = ProfileKey::create([5; 32]);
        let locked = lock(&key, b"a picture").expect("locked");
        let opened = ProfileCipher::new(key).decrypt_avatar(&locked);
        assert_eq!(opened.expect("opened"), b"a picture");
    }
}
