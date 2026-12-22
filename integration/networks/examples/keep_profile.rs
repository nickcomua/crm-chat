//! A test account's bio, name and photo, and the description and photo of the
//! group the scenarios use, noted before a run and put back after it, also
//! after one that broke off:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example keep_profile -- NETWORK ACCOUNT (save | put-back) DIR
//! ```
//!
//! `save` fails when anything cannot be read, and then no run may start. A
//! name is only compared: nothing here changes one. What they are is written
//! to `DIR` alone, not printed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use base64::Engine as _;
use crm_chat_core::{Connection, PhotoPage};
use crm_chat_integration_networks::{sentence::Kind, steps::a::upload};
use crm_chat_network::Network;
use serde::{Deserialize, Serialize};

const GROUP: &str = "Test group";

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Shown {
    /// The bio or description; none where the network has none.
    text: Option<String>,
    /// The photos' ids, the current one first.
    photos: Option<Vec<String>>,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Profile {
    name: String,
    own: Shown,
    group: Option<Shown>,
}

/// Whose: the account's own, or a group's by its id.
type Whose<'a> = Option<&'a str>;

struct Open {
    net: std::sync::Arc<dyn Network>,
    id: String,
    me: String,
}

impl Open {
    async fn photos(&self, whose: Whose<'_>) -> Result<Option<PhotoPage>> {
        // Without `ownPhotos` no scenario changes one.
        let (Some(photos), Some(_)) = (self.net.photos_of(), self.net.own_photos()) else {
            return Ok(None);
        };
        Ok(Some(match whose {
            None => photos.profile_photos(&self.id, &self.me, None).await?,
            Some(chat) => photos.chat_photos(&self.id, chat, None).await?,
        }))
    }

    async fn shown(&self, whose: Whose<'_>) -> Result<Shown> {
        let text = match whose {
            None => match self.net.bio() {
                Some(bio) => Some(bio.own_bio_now(&self.id).await.context("the bio")?.text),
                None => None,
            },
            Some(chat) => match self.net.profiles() {
                Some(profiles) => Some(profiles.chat_profile(&self.id, chat).await?.bio),
                None => None,
            },
        };
        let photos = self.photos(whose).await.context("the photos")?;
        let ids = |page: PhotoPage| page.photos.into_iter().map(|photo| photo.id).collect();
        Ok(Shown {
            text,
            photos: photos.map(ids),
        })
    }

    async fn group(&self) -> Result<Option<String>> {
        let rows = self.net.chat_previews(&self.id).await?;
        let found = rows.into_iter().find(|row| row.title == GROUP);
        Ok(found.map(|row| row.id))
    }

    async fn save(&self, whose: Whose<'_>, file: &Path) -> Result<Shown> {
        let shown = self.shown(whose).await?;
        let page = self.photos(whose).await?.unwrap_or_default();
        if let Some(media) = page.photos.first().and_then(|photo| photo.media.as_ref()) {
            let data = self.net.file(&self.id, media.file_id).await?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(data)?;
            ensure!(!bytes.is_empty(), "the current photo is empty");
            std::fs::write(file, bytes)?;
        }
        ensure!(
            shown == self.shown(whose).await?,
            "it reads differently twice"
        );
        Ok(shown)
    }

    async fn put_back(&self, what: &str, whose: Whose<'_>, was: &Shown, file: &Path) -> Result<()> {
        let now = self.shown(whose).await?;
        if let (Some(was), true) = (&was.text, was.text != now.text) {
            println!("{what}: the text had changed, putting it back");
            match (whose, self.net.bio(), self.net.profiles()) {
                (None, Some(bio), _) => drop(bio.set_own_bio(&self.id, was).await?),
                (Some(chat), _, Some(profiles)) => {
                    profiles.set_description(&self.id, chat, was).await?;
                }
                _ => bail!("{what}: the network cannot change it"),
            }
        }
        let (Some(was), Some(now), Some(own)) = (&was.photos, &now.photos, self.net.own_photos())
        else {
            return Ok(());
        };
        for new in now.iter().filter(|photo| !was.contains(photo)) {
            println!("{what}: deleting a photo that was not there");
            match whose {
                None => own.delete_own_photo(&self.id, new).await?,
                Some(chat) => own.delete_chat_photo(&self.id, chat, new).await?,
            };
        }
        let left = self.photos(whose).await?.unwrap_or_default();
        let gone = |id: &String| left.photos.iter().all(|photo| photo.id != *id);
        if was.first().is_some_and(gone) {
            println!("{what}: the photo was gone, putting it back");
            let bytes = std::fs::read(file).context("the kept photo")?;
            let name = "photo.jpg".to_owned();
            let net = self.net.as_ref();
            let file = upload(net, &self.id, Kind::Photo, name, &bytes, String::new(), 0).await?;
            match whose {
                None => own.add_own_photo(&self.id, file).await?,
                Some(chat) => own.add_chat_photo(&self.id, chat, file).await?,
            };
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, command, dir] = args.as_slice() else {
        bail!("NETWORK ACCOUNT (save | put-back) DIR");
    };
    let root = std::env::var_os("CRM_CHAT_TEST_ACCOUNTS").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".local/share/crm-chat-dev"),
        PathBuf::from,
    );
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let net = (entry.open)(root.join(network).join(account)).await?;
    let known = net.restore().await?;
    let known = known.first().ok_or_else(|| anyhow!("no account"))?;
    let id = known.id.clone();
    for _ in 0..60 {
        if net.connection(&id).await? == Connection::Ready {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    ensure!(
        net.connection(&id).await? == Connection::Ready,
        "not connected"
    );
    let me = match network.as_str() {
        "telegram" => format!("user:{}", known.user),
        _ => known.user.clone(),
    };
    let open = Open { net, id, me };
    let dir = PathBuf::from(dir);
    let file = dir.join("profile.json");
    let (own, of_group) = (dir.join("own.jpg"), dir.join("group.jpg"));
    let group = open.group().await?;
    match command.as_str() {
        "save" => {
            ensure!(!file.exists(), "{} is kept already", file.display());
            std::fs::create_dir_all(&dir)?;
            let profile = Profile {
                name: known.title.clone(),
                own: open.save(None, &own).await.context("the profile")?,
                group: match &group {
                    Some(chat) => Some(
                        open.save(Some(chat), &of_group)
                            .await
                            .context("the group")?,
                    ),
                    None => None,
                },
            };
            let told = |shown: &Shown| {
                format!(
                    "text {}, {} photos",
                    match shown.text.as_deref() {
                        None => "not read",
                        Some("") => "empty",
                        Some(_) => "set",
                    },
                    shown.photos.as_ref().map_or(0, Vec::len)
                )
            };
            println!("own: {}", told(&profile.own));
            println!("group: {:?}", profile.group.as_ref().map(told));
            std::fs::write(&file, serde_json::to_vec(&profile)?)?;
        }
        "put-back" => {
            let was: Profile = serde_json::from_slice(&std::fs::read(&file)?)?;
            open.put_back("own", None, &was.own, &own).await?;
            if let (Some(was), Some(chat)) = (&was.group, &group) {
                open.put_back("group", Some(chat), was, &of_group).await?;
            }
            println!("name as before: {}", was.name == known.title);
            println!("own as before: {}", open.shown(None).await? == was.own);
            if let (Some(was), Some(chat)) = (&was.group, &group) {
                println!("group as before: {}", open.shown(Some(chat)).await? == *was);
            }
        }
        other => bail!("save or put-back, not {other}"),
    }
    open.net.close().await;
    Ok(())
}
